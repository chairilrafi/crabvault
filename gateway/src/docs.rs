use utoipa::{OpenApi, ToSchema};

use crate::routes::types::{ListResponse, UploadResponse};

/// Upload response schema.
#[derive(ToSchema)]
#[allow(dead_code)]
struct UploadOk(UploadResponse);

/// Upload an object (raw bytes body). Requires `X-API-Key`.
#[utoipa::path(
    post,
    path = "/v1/buckets/{bucket}/objects/{*path}",
    request_body = Vec<u8>,
    params(
        ("bucket" = String, Path, description = "Bucket name (snake_case)"),
        ("path" = String, Path, description = "Object path, may be nested (snake_case)"),
        ("compress" = Option<String>, Query, description = "Set to 1/true to gzip at rest"),
    ),
    responses(
        (status = 201, description = "Object uploaded", body = UploadResponse),
        (status = 400, description = "Invalid bucket or path"),
        (status = 401, description = "Missing or invalid API key"),
        (status = 403, description = "Bucket outside app scope"),
        (status = 413, description = "Payload too large"),
    ),
    tag = "objects"
)]
#[allow(dead_code)]
fn upload_object() -> UploadResponse {
    unimplemented!()
}

/// Download an object's bytes.
#[utoipa::path(
    get,
    path = "/v1/buckets/{bucket}/objects/{*path}",
    params(
        ("bucket" = String, Path, description = "Bucket name"),
        ("path" = String, Path, description = "Object path"),
    ),
    responses(
        (status = 200, description = "Object bytes", content_type = "application/octet-stream"),
        (status = 400, description = "Invalid bucket or path"),
        (status = 404, description = "Object not found"),
    ),
    tag = "objects"
)]
#[allow(dead_code)]
fn download_object() {}

/// Public download via clean app-scoped URL.
#[utoipa::path(
    get,
    path = "/files/{app}/{bucket}/{*path}",
    params(
        ("app" = String, Path, description = "App name"),
        ("bucket" = String, Path, description = "Bucket name"),
        ("path" = String, Path, description = "Object path"),
    ),
    responses(
        (status = 200, description = "Object bytes", content_type = "application/octet-stream"),
        (status = 400, description = "Invalid app, bucket, or path"),
        (status = 404, description = "Object not found"),
    ),
    tag = "objects"
)]
#[allow(dead_code)]
fn public_download_object() {}

/// List object keys in a bucket.
#[utoipa::path(
    get,
    path = "/v1/buckets/{bucket}",
    params(
        ("bucket" = String, Path, description = "Bucket name"),
        ("prefix" = Option<String>, Query, description = "Filter keys by prefix"),
    ),
    responses(
        (status = 200, description = "Object keys", body = ListResponse),
        (status = 400, description = "Invalid bucket or prefix"),
    ),
    tag = "objects"
)]
#[allow(dead_code)]
fn list_objects() -> ListResponse {
    unimplemented!()
}

/// Delete an object. Requires `X-API-Key`.
#[utoipa::path(
    delete,
    path = "/v1/buckets/{bucket}/objects/{*path}",
    params(
        ("bucket" = String, Path, description = "Bucket name"),
        ("path" = String, Path, description = "Object path"),
    ),
    responses(
        (status = 204, description = "Object deleted"),
        (status = 400, description = "Invalid bucket or path"),
        (status = 401, description = "Missing or invalid API key"),
        (status = 403, description = "Bucket outside app scope"),
    ),
    tag = "objects"
)]
#[allow(dead_code)]
fn delete_object() {}

/// OpenAPI document describing the whole API.
#[derive(OpenApi)]
#[openapi(
    paths(
        upload_object,
        download_object,
        public_download_object,
        list_objects,
        delete_object,
    ),
    components(schemas(UploadResponse, ListResponse, UploadOk)),
    info(
        title = "Crabvault API",
        version = "0.1.0",
        description = "Storage gateway in front of an S3-compatible object store. \
                       Write/delete require an X-API-Key; reads are public."
    )
)]
pub struct ApiDoc;

/// Render the OpenAPI document as JSON.
pub fn spec_json() -> String {
    ApiDoc::openapi()
        .to_json()
        .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"))
}

/// A minimal self-contained HTML page showing the spec (works without CDN network in homelab).
pub fn docs_html() -> String {
    let spec = spec_json();
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Crabvault API</title>
<style>
body {{ font-family: -apple-system, Segoe UI, Roboto, sans-serif; margin: 2rem auto; max-width: 46rem; padding: 0 1rem; color: #1a1a1a; }}
pre {{ background: #f4f4f4; padding: 1rem; border-radius: 8px; overflow-x: auto; }}
code {{ font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: .9rem; }}
h1 {{ font-size: 1.5rem; }}
.endpoint {{ font-weight: 600; }}
</style>
</head>
<body>
<h1>🦀 Crabvault API</h1>
<p>Storage gateway. Write/delete operations require an <code>X-API-Key</code> header.
Reads are public.</p>
<p>Interactive explorer: <a href="/scalar">Scalar</a> · JSON spec: <a href="/openapi.json">openapi.json</a></p>
<pre><code># upload
curl -X POST 'http://localhost:8080/v1/buckets/avatars/objects/user_1.png?compress=1' \
  -H 'x-api-key: YOUR_KEY' -H 'content-type: image/png' --data-binary @avatar.png

# download (public)
curl 'http://localhost:8080/files/accounts/avatars/user_1.png'

# list
curl 'http://localhost:8080/v1/buckets/avatars'

# delete
curl -X DELETE 'http://localhost:8080/v1/buckets/avatars/objects/user_1.png' \
  -H 'x-api-key: YOUR_KEY'
</code></pre>
<p>Current API description is served as raw JSON below.</p>
<h2>openapi.json</h2>
<pre><code id="spec"></code></pre>
<script>document.getElementById('spec').textContent = JSON.stringify({spec}, null, 2);</script>
</body>
</html>"#
    )
    .replace("{spec}", &spec)
}
/// Interactive Scalar API reference page backed by `/openapi.json`.
pub fn scalar_html() -> String {
    r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Crabvault API Reference</title>
</head>
<body>
<script id="api-reference" data-url="/openapi.json"></script>
<script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference"></script>
</body>
</html>"#
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_is_valid_json_with_paths() {
        let json = spec_json();
        let v: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert!(v.get("paths").is_some());
        let paths = v["paths"].as_object().unwrap();
        assert!(paths.contains_key("/v1/buckets/{bucket}/objects/{*path}"));
        assert!(paths.contains_key("/files/{app}/{bucket}/{*path}"));
        assert!(paths.contains_key("/v1/buckets/{bucket}"));
    }

    #[test]
    fn docs_html_embeds_spec() {
        let html = docs_html();
        assert!(html.contains("Crabvault API"));
        assert!(html.contains("openapi"));
        assert!(html.contains("/scalar"));
    }

    #[test]
    fn scalar_html_references_openapi() {
        let html = scalar_html();
        assert!(html.contains("/openapi.json"));
        assert!(html.contains("@scalar/api-reference"));
    }
}
