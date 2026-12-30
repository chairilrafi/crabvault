use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, Response};
use axum::response::IntoResponse;

use crate::compress;
use crate::error::ApiError;
use crate::mapper;
use crate::state::AppState;

/// The app segment is informational: the bucket is already globally unique and paths are
/// validated on upload. `/files/{app}/...` exists purely as a clean public URL shape.
fn validate_app_segment(app: &str) -> Result<(), ApiError> {
    if mapper::valid_slug_segment(app) {
        Ok(())
    } else {
        Err(ApiError::BadRequest(format!("invalid app segment: {app}")))
    }
}

/// Download via `/v1/buckets/{bucket}/objects/{path}` (public read).
pub async fn download(
    State(state): State<AppState>,
    Path((bucket, path)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    serve(&state, &bucket, path.trim_start_matches('/')).await
}

/// Download via `/files/{app}/{bucket}/{path}` (public read, app-scoped URL).
pub async fn public_download(
    State(state): State<AppState>,
    Path((app, bucket, path)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    validate_app_segment(&app)?;
    serve(&state, &bucket, path.trim_start_matches('/')).await
}

async fn serve(state: &AppState, bucket: &str, path: &str) -> Result<impl IntoResponse, ApiError> {
    if !mapper::valid_bucket(bucket) {
        return Err(ApiError::BadRequest(format!(
            "invalid bucket name: {bucket}"
        )));
    }
    if !mapper::valid_object_path(path) {
        return Err(ApiError::BadRequest(format!("invalid object path: {path}")));
    }

    let prefix = state.config.key_prefix.trim_matches('/');
    let key = if prefix.is_empty() {
        path.to_string()
    } else {
        format!("{prefix}/{path}")
    };

    let bytes = match crate::s3::get_object(&state.s3, bucket, &key).await {
        Ok(b) => b,
        Err(crate::s3::S3Error::NotFound) => {
            return Err(ApiError::NotFound(format!("{bucket}/{path}")));
        }
        Err(e) => return Err(ApiError::Internal(e.to_string())),
    };

    let content_type = infer_content_type(path);
    let (final_bytes, encoding_header) = if compress::is_gzipped(&bytes) {
        // Stored compressed: transparently decompress and mark the encoding so HTTP
        // clients negotiate properly. Serving gzip bytes directly without declaring
        // Content-Encoding confuses browsers.
        match compress::decompress(&bytes) {
            Ok(plain) => (
                plain,
                Some((
                    header::CONTENT_ENCODING,
                    HeaderValue::from_static("identity"),
                )),
            ),
            Err(_) => (bytes.to_vec(), None),
        }
    } else {
        (bytes.to_vec(), None)
    };

    let mut response = Response::new(Body::from(final_bytes));
    if let Some((name, val)) = encoding_header {
        response.headers_mut().insert(name, val);
    }
    let ctype = HeaderValue::from_str(&content_type)
        .unwrap_or(HeaderValue::from_static("application/octet-stream"));
    response.headers_mut().insert(header::CONTENT_TYPE, ctype);
    Ok(response)
}

/// Map a file extension to a content type. Fallback is octet-stream.
fn infer_content_type(path: &str) -> String {
    let ext = path.rsplit('.').next().unwrap_or("");
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "txt" | "md" => "text/plain",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "application/javascript",
        "csv" => "text/csv",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_common_types() {
        assert_eq!(infer_content_type("a/b/c.png"), "image/png");
        assert_eq!(infer_content_type("file.JSON"), "application/json");
        assert_eq!(infer_content_type("noext"), "application/octet-stream");
    }

    #[test]
    fn validates_app_segments() {
        assert!(validate_app_segment("accounts").is_ok());
        assert!(validate_app_segment("sesify-stg").is_ok());
        assert!(validate_app_segment("Accounts").is_err());
        assert!(validate_app_segment("-leading").is_err());
        assert!(validate_app_segment("trailing-").is_err());
    }
}
