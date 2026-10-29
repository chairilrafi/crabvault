use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use bytes::Bytes;
use serde::Deserialize;

use crate::auth::AuthenticatedApp;
use crate::compress;
use crate::error::ApiError;
use crate::mapper;
use crate::routes::scope;
use crate::routes::types::UploadResponse;
use crate::state::AppState;

/// Query parameters accepted by the upload endpoint.
#[derive(Debug, Deserialize)]
pub struct UploadQuery {
    /// Set to "1"/"true" to gzip-compress the object at rest.
    #[serde(default)]
    pub compress: Option<String>,
}

/// Upload raw bytes as an object. Requires `X-API-Key`.
///
/// The object is stored under `key_prefix` + `{path}` in the backing bucket.
/// Returns `201` with the public URL and metadata, or an RFC 7807 problem on error.
pub async fn upload(
    State(state): State<AppState>,
    Path((bucket, path)): Path<(String, String)>,
    Query(query): Query<UploadQuery>,
    headers: HeaderMap,
    app: AuthenticatedApp,
    body: Bytes,
) -> Result<(axum::http::StatusCode, Json<UploadResponse>), ApiError> {
    let path = path.trim_start_matches('/').to_string();
    if !mapper::valid_bucket(&bucket) {
        return Err(ApiError::BadRequest(format!(
            "invalid bucket name: {bucket}"
        )));
    }
    if !mapper::valid_object_path(&path) {
        return Err(ApiError::BadRequest(format!("invalid object path: {path}")));
    }
    scope::ensure_scope(&state.config, &app.name, &bucket).map_err(ApiError::Forbidden)?;

    let content_type = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();

    let should_compress = matches!(query.compress.as_deref(), Some("1" | "true" | "yes" | "on"));

    let (stored, compressed) = if should_compress {
        (compress::compress(&body), true)
    } else {
        (body.to_vec(), false)
    };
    let size = stored.len() as u64;

    let key = build_key(&state.config.key_prefix, &bucket, &path);

    let etag = crate::s3::put_object(&state.s3, &bucket, &key, Bytes::from(stored))
        .await
        .map_err(ApiError::from)?;

    let public_base = state.public_base_url.clone();
    let url = format!("{public_base}/files/{}/{bucket}/{path}", app.name);

    Ok((
        axum::http::StatusCode::CREATED,
        Json(UploadResponse {
            url,
            size,
            content_type,
            etag,
            compressed,
        }),
    ))
}

/// Build the physical object key from key prefix + logical path.
/// The bucket is a real S3 bucket, so it is never repeated inside the key.
pub fn build_key(key_prefix: &str, _bucket: &str, path: &str) -> String {
    let prefix = key_prefix.trim_matches('/');
    if prefix.is_empty() {
        path.to_string()
    } else {
        format!("{prefix}/{path}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_without_prefix() {
        assert_eq!(build_key("", "avatars", "u1.png"), "u1.png");
    }

    #[test]
    fn key_with_prefix_trims_slashes() {
        assert_eq!(
            build_key("/crabvault/", "avatars", "u1.png"),
            "crabvault/u1.png"
        );
    }
}
