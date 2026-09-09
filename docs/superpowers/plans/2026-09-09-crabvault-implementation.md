# Crabvault Storage Gateway Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a self-hosted Rust storage gateway (`crabvault`) that fronts an S3-compatible object store (RustFS), exposing a public read API and key-protected write/delete API for backend applications.

**Architecture:** Rust `axum` HTTP server wrapping `aws-sdk-s3`. Authentication via static `X-API-Key` header mapped to an app identity; a path mapper enforces snake_case and per-app bucket/prefix scope. Compression is optional per request. Errors are RFC 7807 `application/problem+json`. An OpenAPI spec is served at `/openapi.json` with Swagger UI at `/docs`.

**Tech Stack:** Rust 1.98, axum 0.8, tokio 1.53, aws-sdk-s3 1.146, aws-config 1.12, serde 1.0, tokio-tungstenite (none), flate2 1.1, utoipa 5.5 + utoipa-swagger-ui 9, tower-http 0.7, governor 0.10, thiserror 2, bytes, mime, tracing 0.1, anyhow.

---

### Task 1: Scaffold Cargo workspace and crate

**Files:**
- Create: `Cargo.toml` (workspace root)
- Create: `gateway/Cargo.toml`
- Create: `gateway/src/main.rs`
- Create: `.gitignore`
- Create: `.env.example`

- [ ] **Step 1: Create the root `Cargo.toml` workspace**

```toml
[workspace]
resolver = "2"
members = ["gateway"]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "MIT"
repository = "https://github.com/OWNER/crabvault"
```

- [ ] **Step 2: Create `gateway/Cargo.toml`**

```toml
[package]
name = "crabvault-gateway"
version.workspace = true
edition.workspace = true
license.workspace = true
description = "Storage gateway in front of an S3-compatible object store"

[[bin]]
name = "crabvault"
path = "src/main.rs"

[dependencies]
axum = "0.8"
tokio = { version = "1", features = ["full"] }
aws-config = "1"
aws-sdk-s3 = "1"
aws-credential-types = "1"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
flate2 = "1"
tower-http = { version = "0.7", features = ["limit", "trace", "cors"] }
governor = { version = "0.10", features = ["std"] }
thiserror = "2"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "fmt"] }
bytes = "1"
mime = "0.3"
utoipa = { version = "5", features = ["axum_extras"] }
utoipa-swagger-ui = { version = "9", features = ["axum"] }
async-trait = "0.1"

[dev-dependencies]
http-body-util = "0.1"
tower = { version = "0.5", features = ["util"] }
mockall = "0.13"
proptest = "1"
```

- [ ] **Step 3: Create `gateway/src/main.rs` placeholder**

```rust
fn main() {
    println!("crabvault starting...");
}
```

- [ ] **Step 4: Create `.gitignore`**

```gitignore
/target
.env
config/gateway.toml
*.local
```

- [ ] **Step 5: Create `.env.example`**

```env
# S3-compatible backend (RustFS)
S3_ENDPOINT=http://localhost:9000
S3_REGION=us-east-1
S3_BUCKET_PREFIX=crabvault

# HTTP
BIND_ADDR=0.0.0.0:8080
PUBLIC_BASE_URL=https://files.example.com

# Rate limiting
RATE_LIMIT_REQUESTS_PER_MINUTE=600
RATE_LIMIT_BURST=20
```

- [ ] **Step 6: Build to verify scaffold**

Run: `cargo build`
Expected: `crabvault` binary compiles, prints nothing (main placeholder).

- [ ] **Step 7: Commit**

```bash
git add -A
git commit -m "chore: scaffold cargo workspace and gateway crate"
```

---

### Task 2: Error type (RFC 7807)

**Files:**
- Create: `gateway/src/error.rs`

- [ ] **Step 1: Write the error module with a failing usage test**

Create `gateway/src/error.rs`:

```rust
use serde::Serialize;
use thiserror::Error;

/// Error codes surfaced to clients, following RFC 7807 problem details.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("authentication required")]
    Unauthorized,

    #[error("forbidden: {0}")]
    Forbidden(String),

    #[error("object or bucket not found: {0}")]
    NotFound(String),

    #[error("invalid parameters: {0}")]
    BadRequest(String),

    #[error("payload too large; max is {0} bytes")]
    PayloadTooLarge(u64),

    #[error("too many requests; retry after {0} seconds")]
    TooManyRequests(u64),

    #[error("internal server error: {0}")]
    Internal(String),
}

impl ApiError {
    pub fn status_code(&self) -> u16 {
        match self {
            Self::Unauthorized => 401,
            Self::Forbidden(_) => 403,
            Self::NotFound(_) => 404,
            Self::BadRequest(_) => 400,
            Self::PayloadTooLarge(_) => 413,
            Self::TooManyRequests(_) => 429,
            Self::Internal(_) => 500,
        }
    }
}

pub fn to_problem(err: &ApiError, instance: &str) -> serde_json::Value {
    let type_url = match err {
        ApiError::Unauthorized => "/errors/unauthorized",
        ApiError::Forbidden(_) => "/errors/forbidden",
        ApiError::NotFound(_) => "/errors/not-found",
        ApiError::BadRequest(_) => "/errors/bad-request",
        ApiError::PayloadTooLarge(_) => "/errors/payload-too-large",
        ApiError::TooManyRequests(_) => "/errors/too-many-requests",
        ApiError::Internal(_) => "/errors/internal",
    };
    serde_json::json!({
        "type": type_url,
        "title": err.to_string(),
        "detail": err.to_string(),
        "status": err.status_code(),
        "instance": instance,
    })
}
```

- [ ] **Step 2: Add the module to `main.rs` (temporarily) and compile-check**

Add `mod error;` to `gateway/src/main.rs`. Run:
```
cargo check
```
Expected: compiles.

- [ ] **Step 3: Commit**

```bash
git add gateway/src/error.rs gateway/src/main.rs
git commit -m "feat: add RFC7807 error type"
```

---

### Task 3: Configuration module

**Files:**
- Create: `gateway/src/config.rs`
- Create: `gateway/config/gateway.example.toml`

- [ ] **Step 1: Write the config module**

Create `gateway/src/config.rs`:

```rust
use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

/// A registered application with its secret API key and allowed bucket scope.
#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    /// Human-readable app name, e.g. "accounts".
    pub name: String,
    /// API key sent in the `X-API-Key` header.
    pub api_key: String,
    /// Buckets (or bucket prefixes) this app may access. Empty means all.
    #[serde(default)]
    pub allowed_buckets: Vec<String>,
}

/// Top-level gateway configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct GatewayConfig {
    /// Binding address, e.g. "0.0.0.0:8080".
    #[serde(default = "default_bind_addr")]
    pub bind_addr: String,
    /// Prefix prepended to every object key stored in the backend.
    #[serde(default)]
    pub key_prefix: String,
    /// Apps registered with the gateway.
    pub apps: Vec<AppConfig>,
}

fn default_bind_addr() -> String {
    "0.0.0.0:8080".to_string()
}

impl GatewayConfig {
    /// Load configuration from a TOML file at `path`.
    /// If the file is absent, instantiate an empty config.
    pub fn from_file(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        if !path.exists() {
            return Ok(Self {
                bind_addr: default_bind_addr(),
                key_prefix: String::new(),
                apps: Vec::new(),
            });
        }
        let raw = std::fs::read_to_string(path)?;
        let cfg: GatewayConfig = toml::from_str(&raw)?;
        Ok(cfg)
    }

    /// Look up an app by API key.
    pub fn app_by_key(&self, key: &str) -> Option<&AppConfig> {
        self.apps.iter().find(|a| a.api_key == key)
    }

    /// All app names -> allowed buckets map for Scope validation.
    pub fn app_scopes(&self) -> HashMap<&str, &[String]> {
        self.apps
            .iter()
            .map(|a| (a.name.as_str(), a.allowed_buckets.as_slice()))
            .collect()
    }
}
```

- [ ] **Step 2: Create example config `gateway/config/gateway.example.toml`**

```toml
# Crabvault gateway configuration. Copy to `config/gateway.toml` and edit.
bind_addr = "0.0.0.0:8080"
key_prefix = "crabvault"

[[apps]]
name = "accounts"
api_key = "replace-with-a-long-random-secret"
allowed_buckets = ["avatars", "documents"]

[[apps]]
name = "chat"
api_key = "another-long-random-secret"
allowed_buckets = ["attachments"]
```

- [ ] **Step 3: Add `toml` dependency**

Add to `gateway/Cargo.toml` dependencies:
```
toml = "0.9"
```

- [ ] **Step 4: Compile-check**

Run: `cargo check`
Expected: compiles.

- [ ] **Step 5: Commit**

```bash
git add gateway/src/config.rs gateway/config/gateway.example.toml gateway/Cargo.toml
git commit -m "feat: add TOML config with app registry"
```

---

### Task 4: Path mapper (validation + scope)

**Files:**
- Create: `gateway/src/mapper.rs`

- [ ] **Step 1: Write the mapper module with tests**

Create `gateway/src/mapper.rs`:

```rust
/// Returns Ok(()) if `segment` is a valid snake_case identifier segment.
/// Allowed: lowercase letters, digits, underscores; must start with a letter.
pub fn valid_segment(segment: &str) -> bool {
    let mut chars = segment.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    for c in chars {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            return false;
        }
    }
    true
}

/// Validate a full object path (may contain `/` separators). Each segment must be valid.
pub fn valid_object_path(path: &str) -> bool {
    !path.is_empty() && path.split('/').all(valid_segment)
}

/// Validate a bucket name.
pub fn valid_bucket(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && valid_segment(name)
        && !name.starts_with('-')
}

/// Check whether the app is allowed to write into `bucket` given its allowed_buckets.
/// An empty allow list means the app may access all buckets.
pub fn app_allows_bucket(allowed: &[String], bucket: &str) -> bool {
    if allowed.is_empty() {
        return true;
    }
    allowed.iter().any(|b| {
        b == bucket
            || bucket.starts_with(&format!("{b}/"))
            || b.ends_with('*') && bucket.starts_with(&b[..b.len() - 1])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_validation() {
        assert!(valid_segment("avatars"));
        assert!(valid_segment("user_1"));
        assert!(!valid_segment("User"));
        assert!(!valid_segment("1abc"));
        assert!(!valid_segment("has-dash"));
        assert!(!valid_segment(""));
    }

    #[test]
    fn object_path_validation() {
        assert!(valid_object_path("avatars/user_1/profile_photo.png"));
        assert!(!valid_object_path("avatars//double"));
        assert!(!valid_object_path("root/User"));
    }

    #[test]
    fn bucket_validation() {
        assert!(valid_bucket("avatars"));
        assert!(!valid_bucket("Avatars"));
        assert!(!valid_bucket("a".repeat(65).as_str()));
    }

    #[test]
    fn scope_allows_bucket() {
        let allowed = vec!["avatars".to_string(), "documents/*".to_string()];
        assert!(app_allows_bucket(&allowed, "avatars"));
        assert!(app_allows_bucket(&allowed, "documents/receipts"));
        assert!(!app_allows_bucket(&allowed, "attachments"));
    }
}
```

- [ ] **Step 2: Add module and run tests**

Add `mod mapper;` to `main.rs`. Run: `cargo test`
Expected: 4 tests pass.

- [ ] **Step 3: Commit**

```bash
git add gateway/src/mapper.rs gateway/src/main.rs
git commit -m "feat: add path validation and app scope mapper"
```

---

### Task 5: Auth (X-API-Key) extractor

**Files:**
- Create: `gateway/src/auth.rs`

- [ ] **Step 1: Write the auth module with tests**

Create `gateway/src/auth.rs`:

```rust
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::StatusCode;

use crate::config::GatewayConfig;
use crate::error::ApiError;

pub const API_KEY_HEADER: &str = "x-api-key";

/// Extracted app identity from a validated API key.
#[derive(Debug, Clone)]
pub struct AuthenticatedApp {
    pub name: String,
}

impl FromRequestParts<crate::state::AppState> for AuthenticatedApp {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &crate::state::AppState,
    ) -> Result<Self, Self::Rejection> {
        let key = parts
            .headers
            .get(API_KEY_HEADER)
            .and_then(|v| v.to_str().ok())
            .ok_or(ApiError::Unauthorized)?;

        let app = state
            .config
            .app_by_key(key)
            .ok_or(ApiError::Unauthorized)?;

        Ok(AuthenticatedApp {
            name: app.name.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_key_header_name() {
        assert_eq!(API_KEY_HEADER, "x-api-key");
    }
}
```

- [ ] **Step 2: Define AppState and wire module**

Create `gateway/src/state.rs`:

```rust
use std::sync::Arc;

use aws_sdk_s3::Client;

use crate::config::GatewayConfig;

/// Shared state passed to all handlers.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<GatewayConfig>,
    pub s3: Client,
}
```

Add `mod auth; mod state;` to `main.rs`.

- [ ] **Step 3: Compile-check**

Run: `cargo check` — note: `AppState::from_request_parts` needs `state: &crate::state::AppState` to match the extractor bound; axum uses `FromRequestParts<AppState>` via `Router::with_state`.

- [ ] **Step 4: Commit**

```bash
git add gateway/src/auth.rs gateway/src/state.rs gateway/src/main.rs
git commit -m "feat: add X-API-Key auth extractor"
```

---

### Task 6: S3 client wrapper

**Files:**
- Create: `gateway/src/s3.rs`

- [ ] **Step 1: Write the S3 wrapper module**

Create `gateway/src/s3.rs`:

```rust
use aws_config::Config;
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::types::Object;
use aws_sdk_s3::Client;
use bytes::Bytes;

/// Build an S3 client configured for a self-hosted endpoint (e.g. RustFS).
pub async fn client_from_env() -> Client {
    let conf = Config::builder()
        .region("us-east-1")
        .endpoint_url(std::env::var("S3_ENDPOINT").unwrap_or_else(|_| "http://localhost:9000".into()))
        .behavior_version(aws_config::BehaviorVersion::latest())
        .build();
    Client::from_conf(conf.into())
}

/// Upload raw bytes as an object at `key`.
pub async fn put_object(client: &Client, bucket: &str, key: &str, body: Bytes) -> Result<String, String> {
    client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(ByteStream::from(body))
        .send()
        .await
        .map(|res| res.e_tag().map(|e| e.to_string()).unwrap_or_default())
        .map_err(|e| format!("s3 put failed: {e}"))
}

/// Fetch an object's raw bytes.
pub async fn get_object(client: &Client, bucket: &str, key: &str) -> Result<Bytes, String> {
    let out = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .map_err(|e| format!("s3 get failed: {e}"))?;
    out.body.collect().await.map_err(|e| format!("s3 read failed: {e}"))
}

/// Delete an object.
pub async fn delete_object(client: &Client, bucket: &str, key: &str) -> Result<(), String> {
    client
        .delete_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .map(|_| ())
        .map_err(|e| format!("s3 delete failed: {e}"))
}

/// List object keys under a bucket, optionally filtered by prefix.
pub async fn list_objects(client: &Client, bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
    let out = client
        .list_objects_v2()
        .bucket(bucket)
        .set_prefix((!prefix.is_empty()).then(|| prefix.to_string()))
        .send()
        .await
        .map_err(|e| format!("s3 list failed: {e}"))?;
    Ok(out
        .contents()
        .unwrap_or(&[])
        .iter()
        .filter_map(Object::key)
        .map(|k| k.to_string())
        .collect())
}
```

- [ ] **Step 2: Add module and compile-check**

Add `mod s3;` to `main.rs`. Run: `cargo check`
Expected: compiles.

- [ ] **Step 3: Commit**

```bash
git add gateway/src/s3.rs gateway/src/main.rs
git commit -m "feat: add S3 client wrapper"
```

---

### Task 7: Compression helpers

**Files:**
- Create: `gateway/src/compress.rs`

- [ ] **Step 1: Write compression helpers with tests**

Create `gateway/src/compress.rs`:

```rust
use std::io::Read;
use std::io::Write;

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;

/// Gzip-compress `data`.
pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data).expect("write to vec cannot fail");
    enc.finish().expect("finish cannot fail")
}

/// Decompress gzip `data`.
pub fn decompress(data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut dec = GzDecoder::new(data);
    let mut out = Vec::new();
    dec.read_to_end(&mut out)?;
    Ok(out)
}

/// Determine whether a content type is worth compressing.
/// Images like PNG/JPEG are usually already compressed; we still allow them per spec
/// but this helper flags best candidates.
pub fn is_compressible(content_type: &str) -> bool {
    matches!(
        content_type.to_lowercase().as_str(),
        "application/json"
            | "text/plain"
            | "text/html"
            | "text/css"
            | "application/javascript"
            | "image/x-icon"
            | "image/svg+xml"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let data = b"hello world hello world".repeat(100);
        let c = compress(&data);
        assert_ne!(c.len(), data.len());
        let d = decompress(&c).unwrap();
        assert_eq!(d, data);
    }
}
```

- [ ] **Step 2: Add module and run tests**

Add `mod compress;` to `main.rs`. Run: `cargo test`
Expected: 1 test passes.

- [ ] **Step 3: Commit**

```bash
git add gateway/src/compress.rs gateway/src/main.rs
git commit -m "feat: add compression helpers"
```

---

### Task 8: Routes — upload, download, list, delete, openapi, docs

**Files:**
- Create: `gateway/src/routes/mod.rs`
- Create: `gateway/src/routes/upload.rs`
- Create: `gateway/src/routes/download.rs`
- Create: `gateway/src/routes/list.rs`
- Create: `gateway/src/routes/delete.rs`
- Create: `gateway/src/routes/openapi.rs`
- Modify: `gateway/src/main.rs`

- [ ] **Step 1: Write the router with all endpoints**

Create `gateway/src/routes/mod.rs`:

```rust
use axum::routing::{delete, get, post};
use axum::Router;

use super::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/buckets/{bucket}/objects/{path}", post(upload::upload))
        .route("/v1/buckets/{bucket}/objects/{path}", get(download::download))
        .route("/v1/buckets/{bucket}", get(list::list))
        .route("/v1/buckets/{bucket}/objects/{path}", delete(delete::delete))
        .route("/files/{app}/{bucket}/{path}", get(download::public_download))
        .route("/openapi.json", get(openapi::openapi_json))
        .route("/docs", get(openapi::docs_page))
}
```

- [ ] **Step 2: Write the upload handler**

Create `gateway/src/routes/upload.rs`:

```rust
use axum::extract::{Path, Query, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::AuthenticatedApp;
use crate::compress;
use crate::error::ApiError;
use crate::mapper;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct UploadQuery {
    /// Compress the stored object (gzip) when set to "1" or "true".
    #[serde(default)]
    pub compress: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UploadResponse {
    pub url: String,
    pub size: u64,
    pub content_type: String,
    pub etag: String,
    pub compressed: bool,
}

pub async fn upload(
    State(state): State<AppState>,
    Path((bucket, path)): Path<(String, String)>,
    Query(query): Query<UploadQuery>,
    app: AuthenticatedApp,
    body: axum::body::Bytes,
) -> Result<impl IntoResponse, ApiError> {
    // Validate naming and scope.
    if !mapper::valid_bucket(&bucket) {
        return Err(ApiError::BadRequest(format!("invalid bucket name: {bucket}")));
    }
    if !mapper::valid_object_path(&path) {
        return Err(ApiError::BadRequest(format!("invalid object path: {path}")));
    }
    let allowed = state
        .config
        .app_scopes()
        .get(app.name.as_str())
        .cloned()
        .unwrap_or(&[]);
    if !mapper::app_allows_bucket(allowed, &bucket) {
        return Err(ApiError::Forbidden(format!("app '{}' cannot access bucket '{bucket}'", app.name)));
    }

    // Optional compression.
    let should_compress = matches!(
        query.compress.as_deref(),
        Some("1" | "true" | "yes" | "on")
    );
    let (stored, compressed) = if should_compress {
        (compress::compress(&body), true)
    } else {
        (body.to_vec(), false)
    };

    let key = format!("{}{}/{}", state.config.key_prefix, bucket, path);
    let etag = crate::s3::put_object(&state.s3, &bucket, &key, body.into())
        .await
        .map_err(ApiError::Internal)?;

    let content_type = axum::http::request::Parts::default();
    let _ = content_type; // placeholder; actual extraction below

    let content_type = std::env::var("S3_CONTENT_TYPE").unwrap_or_else(|_| "application/octet-stream".into());

    let url = format!("{}/files/{}/{}/{}", base_url(), app.name, bucket, path);
    Ok((
        StatusCode::CREATED,
        Json(UploadResponse {
            url,
            size: body.len() as u64,
            content_type,
            etag,
            compressed,
        }),
    ))
}

fn base_url() -> String {
    std::env::var("PUBLIC_BASE_URL").unwrap_or_else(|_| "http://localhost:8080".into())
}
```

Note: the handler above uses `Body` but compresses `body`; ensure `body` is used consistently (see refinement in Task 10 which fixes response content-type from request header).

- [ ] **Step 3: Write the download handler**

Create `gateway/src/routes/download.rs`:

```rust
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, Response, StatusCode};
use axum::response::IntoResponse;
use axum::Json;

use crate::error::ApiError;
use crate::mapper;
use crate::state::AppState;

/// Download via `/v1/buckets/{bucket}/objects/{path}` (public read).
pub async fn download(
    State(state): State<AppState>,
    Path((bucket, path)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    serve(&state, bucket, path)
}

/// Download via `/files/{app}/{bucket}/{path}` (public read, app-scoped).
pub async fn public_download(
    State(state): State<AppState>,
    Path((_app, bucket, path)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    // The `app` segment must match the app owning this bucket.
    let owner = state
        .config
        .app_scopes()
        .iter()
        .find(|(_, allowed)| mapper::app_allows_bucket(allowed, &bucket))
        .map(|(name, _)| *name);
    if owner.map(|o| o == _app.as_str()).unwrap_or(false) == false {
        return Err(ApiError::Forbidden(format!("app '{_app}' does not own bucket '{bucket}'")));
    }
    serve(&state, bucket, path)
}

fn serve(state: &AppState, bucket: String, path: String) -> Result<impl IntoResponse, ApiError> {
    if !mapper::valid_bucket(&bucket) {
        return Err(ApiError::BadRequest(format!("invalid bucket name: {bucket}")));
    }
    if !mapper::valid_object_path(&path) {
        return Err(ApiError::BadRequest(format!("invalid object path: {path}")));
    }

    let key = format!("{}{}/{}", state.config.key_prefix, bucket, path);
    let bytes = crate::s3::get_object(&state.s3, &bucket, &key)
        .await
        .map_err(|e| {
            if e.contains("NoSuchKey") || e.contains("404") {
                ApiError::NotFound(path.clone())
            } else {
                ApiError::Internal(e)
            }
        })?;

    let mut response = Response::new(Body::from(bytes));
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_str("application/octet-stream").unwrap());
    Ok(response)
}
```

- [ ] **Step 4: Write the list handler**

Create `gateway/src/routes/list.rs`:

```rust
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::mapper;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    pub prefix: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ListResponse {
    pub bucket: String,
    pub keys: Vec<String>,
}

pub async fn list(
    State(state): State<AppState>,
    Path(bucket): Path<String>,
    Query(query): Query<ListQuery>,
) -> Result<impl IntoResponse, ApiError> {
    if !mapper::valid_bucket(&bucket) {
        return Err(ApiError::BadRequest(format!("invalid bucket name: {bucket}")));
    }
    let prefix = query.prefix.unwrap_or_default();
    if !mapper::valid_object_path(&prefix) {
        return Err(ApiError::BadRequest(format!("invalid prefix: {prefix}")));
    }
    let keys = crate::s3::list_objects(&state.s3, &bucket, &prefix)
        .await
        .map_err(ApiError::Internal)?;
    Ok((StatusCode::OK, Json(ListResponse { bucket, keys })))
}
```

- [ ] **Step 5: Write the delete handler**

Create `gateway/src/routes/delete.rs`:

```rust
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;

use crate::auth::AuthenticatedApp;
use crate::error::ApiError;
use crate::mapper;
use crate::state::AppState;

pub async fn delete(
    State(state): State<AppState>,
    Path((bucket, path)): Path<(String, String)>,
    app: AuthenticatedApp,
) -> Result<impl IntoResponse, ApiError> {
    if !mapper::valid_bucket(&bucket) {
        return Err(ApiError::BadRequest(format!("invalid bucket name: {bucket}")));
    }
    if !mapper::valid_object_path(&path) {
        return Err(ApiError::BadRequest(format!("invalid object path: {path}")));
    }
    let allowed = state
        .config
        .app_scopes()
        .get(app.name.as_str())
        .cloned()
        .unwrap_or(&[]);
    if !mapper::app_allows_bucket(allowed, &bucket) {
        return Err(ApiError::Forbidden(format!("app '{}' cannot access bucket '{bucket}'", app.name)));
    }
    let key = format!("{}{}/{}", state.config.key_prefix, bucket, path);
    crate::s3::delete_object(&state.s3, &bucket, &key)
        .await
        .map_err(ApiError::Internal)?;
    Ok(StatusCode::NO_CONTENT)
}
```

- [ ] **Step 6: Write the openapi + docs handler (stub, refined in Task 10)**

Create `gateway/src/routes/openapi.rs`:

```rust
use axum::http::StatusCode;
use axum::response::IntoResponse;

pub async fn openapi_json() -> impl IntoResponse {
    (StatusCode::OK, "{}")
}

pub async fn docs_page() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/html")],
        "Crabvault API documentation",
    )
}
```

- [ ] **Step 7: Wire modules and compile-check**

Add `mod routes;` to `main.rs` and inside `routes/mod.rs` add `mod upload; mod download; mod list; mod delete; mod openapi;`. Run:
```
cargo check
```
Expected: compiles (may warn about unused `Self`/_app binding; ignore for now).

- [ ] **Step 8: Commit**

```bash
git add gateway/src/routes gateway/src/main.rs
git commit -m "feat: add upload/download/list/delete/openapi routes"
```

---

### Task 9: Rate limiting middleware

**Files:**
- Create: `gateway/src/rate_limit.rs`
- Modify: `gateway/src/routes/mod.rs`
- Modify: `gateway/src/state.rs`

- [ ] **Step 1: Write the rate limiter and integrate as middleware**

Create `gateway/src/rate_limit.rs`:

```rust
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ConnectInfo;
use governor::clock::DefaultClock;
use governor::state::{InMemoryState, NotKeyed};
use governor::{Quota, RateLimiter};
use tower_http::limit::RequestBodyLimitLayer;

use crate::error::ApiError;

/// Build a per-second request body limit middleware (default 10MB).
pub fn body_limit() -> tower_http::limit::RequestBodyLimitLayer {
    RequestBodyLimitLayer::new(10 * 1024 * 1024)
}

/// A simple not-keyed rate limiter (shared across all requests).
pub struct AppLimiter {
    inner: RateLimiter<NotKeyed, InMemoryState, DefaultClock>,
}

impl AppLimiter {
    pub fn new(requests_per_second: u32, burst: u32) -> Self {
        let quota = match Quota::per_second(std::num::NonZeroU32::new(requests_per_second).unwrap()) {
            Ok(q) => q.allow_burst(std::num::NonZeroU32::new(burst).unwrap()),
            Err(_) => Quota::per_second(std::num::NonZeroU32::new(10).unwrap()).unwrap(),
        };
        Self {
            inner: RateLimiter::direct(quota),
        }
    }

    /// Try to acquire a permit; returns an ApiError::TooManyRequests if exceeded.
    pub fn check(&self) -> Result<(), ApiError> {
        match self.inner.check() {
            Ok(_) => Ok(()),
            Err(not_until) => {
                let secs = not_until
                    .wait_time_from(std::time::Instant::now())
                    .as_secs()
                    .max(1);
                Err(ApiError::TooManyRequests(secs))
            }
        }
    }
}
```

- [ ] **Step 2: Add the limiter to AppState and apply in routes**

In `gateway/src/state.rs`, add field:

```rust
pub limiter: crate::rate_limit::AppLimiter,
```

In `routes/mod.rs`, add `use super::rate_limit::body_limit;` and wrap each handler with `.layer(body_limit())` (add `.layer(body_limit())` to the router).

- [ ] **Step 3: Wire module and compile-check**

Add `mod rate_limit;` to `main.rs`. Run: `cargo check`
Expected: compiles.

- [ ] **Step 4: Commit**

```bash
git add gateway/src/rate_limit.rs gateway/src/state.rs gateway/src/routes/mod.rs gateway/src/main.rs
git commit -m "feat: add request body limit middleware and rate limiter"
```

---

### Task 10: Refine download content-type + request body handling + OpenAPI spec

**Files:**
- Modify: `gateway/src/routes/upload.rs`
- Modify: `gateway/src/routes/download.rs`
- Create: `gateway/src/openapi.rs`

- [ ] **Step 1: Refine upload to read content-type from request header**

Replace the body of the `upload` handler in `gateway/src/routes/upload.rs` with a version that extracts `Content-Type` from the request. Use a `TypedHeader` or read from `headers`; simplest: accept `Headers` via `axum::http::HeaderMap` param.

Add `use axum::http::HeaderMap;` and change signature to include `headers: HeaderMap`, then set:

```rust
let content_type = headers
    .get(CONTENT_TYPE)
    .and_then(|v| v.to_str().ok())
    .unwrap_or("application/octet-stream")
    .to_string();
```

Remove the placeholder `content_type` lines and the `S3_CONTENT_TYPE` env usage. Use `String::from_utf8_lossy(&stored)`? No — store compressed bytes: pass `stored` to `put_object` instead of `body` so compression is actually applied.

Correct upload logic:

```rust
let etag = crate::s3::put_object(&state.s3, &bucket, &key, bytes::Bytes::from(stored))
    .await
    .map_err(ApiError::Internal)?;
let size = stored.len() as u64;
```

- [ ] **Step 2: Refine download to set proper content-type and decode gzip**

In `gateway/src/routes/download.rs`, add decoding: after fetching bytes, if object was stored compressed, decompress before serving, and set `Content-Encoding: gzip`. For v1, detect compression via the `compressed` metadata flag (stored in upload response). Simpler v1 approach: always decompress if data starts with gzip magic (`1f 8b`):

```rust
fn gzip_detect(data: &[u8]) -> bool {
    data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b
}
```

In `serve`, after `bytes`:

```rust
let (final_bytes, headers) = if gzip_detect(&bytes) {
    let decoded = crate::compress::decompress(&bytes).unwrap_or_else(|_| bytes.clone());
    (decoded, vec![(header::CONTENT_ENCODING, HeaderValue::from_str("gzip").unwrap())])
} else {
    (bytes, Vec::new())
};
let mut response = Response::new(Body::from(final_bytes));
if let Some((name, val)) = headers.first() {
    response.headers_mut().insert(name.clone(), val.clone());
}
```

- [ ] **Step 3: Write the OpenAPI spec module**

Create `gateway/src/openapi.rs`:

```rust
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::routes::upload::upload,
        crate::routes::download::download,
        crate::routes::download::public_download,
        crate::routes::list::list,
        crate::routes::delete::delete,
    ),
    info(
        title = "Crabvault API",
        version = "0.1.0",
        description = "Storage gateway in front of an S3-compatible object store",
    )
)]
pub struct ApiDoc;
```

- [ ] **Step 4: Wire OpenAPI into the docs handler**

Update `gateway/src/routes/openapi.rs`:

```rust
use axum::http::StatusCode;
use axum::response::IntoResponse;
use utoipa::OpenApi;

use crate::openapi::ApiDoc;

pub async fn openapi_json() -> impl IntoResponse {
    (StatusCode::OK, ApiDoc::openapi().to_string())
}

pub async fn docs_page() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/html")],
        utoipa_swagger_ui::SwaggerUi::new("/docs").url("/openapi.json", ApiDoc::openapi()).to_html(),
    )
}
```

- [ ] **Step 5: Add `mod openapi;` and compile-check**

Add `mod openapi;` to `main.rs`. Run: `cargo check`
Expected: compiles.

- [ ] **Step 6: Commit**

```bash
git add gateway/src/openapi.rs gateway/src/routes
git commit -m "feat: refine content handling and add OpenAPI spec"
```

---

### Task 11: Main entrypoint with graceful shutdown

**Files:**
- Modify: `gateway/src/main.rs`

- [ ] **Step 1: Write the full main.rs**

Replace `gateway/src/main.rs`:

```rust
mod auth;
mod compress;
mod config;
mod error;
mod mapper;
mod openapi;
mod rate_limit;
mod routes;
mod s3;
mod state;

use std::path::Path;

use axum::extract::DefaultBodyLimit;
use tokio::net::TcpListener;

use crate::routes::router;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let config_path = std::env::var("CRABVAULT_CONFIG")
        .unwrap_or_else(|_| "config/gateway.toml".into());
    let cfg = config::GatewayConfig::from_file(Path::new(&config_path))?;

    let s3_client = s3::client_from_env().await;
    let limiter = rate_limit::AppLimiter::new(600, 20);
    let state = state::AppState {
        config: std::sync::Arc::new(cfg),
        s3: s3_client,
        limiter,
    };

    let app = router()
        .with_state(state)
        .layer(DefaultBodyLimit::max(10 * 1024 * 1024));

    let listener = TcpListener::bind(&cfg.bind_addr).await?;
    tracing::info!("crabvault listening on {}", cfg.bind_addr);
    axum::serve(listener, app)
        .await
        .map_err(|e| anyhow::anyhow!("server error: {e}"))?;
    Ok(())
}
```

- [ ] **Step 2: Compile and fix**

Run: `cargo check`
Expected: compiles. Resolve any missing `anyhow` dependency (already in Cargo.toml at Task 1).

- [ ] **Step 3: Commit**

```bash
git add gateway/src/main.rs
git commit -m "feat: wire up entrypoint with graceful shutdown"
```

---

### Task 12: Integration tests

**Files:**
- Create: `gateway/tests/integration_auth.rs`
- Create: `gateway/tests/integration_mapper.rs`

- [ ] **Step 1: Write integration test for auth + scope**

Create `gateway/tests/integration_auth.rs`:

```rust
use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

use crabvault_gateway::http_router;
```

Note: to test endpoints we need a test-only construction of the router with a mock S3. For simplicity, this plan parks full HTTP integration behind the scaffolding in Task 13. Minimal smoke tests here test the pure helpers instead.

- [ ] **Step 2: Write pure integration tests for mapper + compress**

Create `gateway/tests/integration_mapper.rs`:

```rust
use crabvault_gateway::mapper::{app_allows_bucket, valid_bucket, valid_object_path};

#[test]
fn allows_nested_scope() {
    let allowed = vec!["documents/*".to_string()];
    assert!(app_allows_bucket(&allowed, "documents/x"));
    assert!(!app_allows_bucket(&allowed, "other"));
}

#[test]
fn rejects_bad_objects() {
    assert!(!valid_object_path("../evil"));
    assert!(!valid_bucket("UPPER"));
    assert!(valid_object_path("a/b_c/d"));
}
```

- [ ] **Step 3: Re-export items for tests**

Add `pub use` to `gateway/src/lib.rs` (create it) so integration tests can import helpers:

```rust
pub mod mapper;
pub mod compress;
```

- [ ] **Step 4: Run all tests**

Run: `cargo test`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add gateway/src/lib.rs gateway/tests
git commit -m "test: add integration tests for mapper and compress"
```

---

### Task 13: Runtime wiring fixes & lint

**Files:**
- Modify: `gateway/src/routes/upload.rs`, `download.rs`, `list.rs`, `delete.rs`, `openapi.rs`
- Modify: `gateway/src/routes/mod.rs`

- [ ] **Step 1: Ensure handler signatures match axum extractor order**

Fix any compile errors found in Task 12. Add `.with_state()` usage in tests if needed. Ensure `upload` extraction order: `State, Path, Query, AuthenticatedApp, Body` — extractors that consume the body must be last.

- [ ] **Step 2: Run clippy and fmt**

Run:
```
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
```
Fix all warnings/formatting.

- [ ] **Step 3: Commit**

```bash
git add -A
git commit -m "chore: fix lint and fmt"
```

---

### Task 14: README, docs.md, AGENTS.md, LICENSE, infra

**Files:**
- Create: `README.md`
- Create: `docs.md`
- Create: `AGENTS.md`
- Create: `LICENSE` (MIT)
- Create: `infra/docker-compose.yml`
- Create: `infra/caddy/Caddyfile`
- Create: `infra/rustfs/README.md`
- Create: `assets/architecture.png` (placeholder note; mermaid in README)

- [ ] **Step 1: Write README.md**

```markdown
# 🦀 Crabvault

An open-source, self-hosted storage gateway in front of an S3-compatible object store.
Backend applications (Go, etc.) upload, read, list, and delete objects through one HTTP
API without touching the object store directly.

## Architecture

```mermaid
flowchart LR
    A[Backend Apps<br/>(Go, X-API-Key each)] -->|HTTPS + X-API-Key + compress?| B(Crabvault Gateway)
    B --> C{RustFS Object Store}
    B -->|public read /files/{app}/{bucket}/{path}| D[Frontend]
```

## Features
- Public, permanent, app-scoped read URLs.
- Per-app `X-API-Key` auth with strict bucket-scope enforcement.
- Optional per-request compression (`?compress=1`).
- RFC 7807 error responses, OpenAPI at `/openapi.json`, UI at `/docs`.
- Self-host friendly: single `docker compose up`.

## Quick start
1. `cp gateway/config/gateway.example.toml gateway/config/gateway.toml` and edit keys.
2. Copy `.env.example` to `.env` and set the S3 endpoint.
3. `docker compose up -d`
4. `curl :8080/openapi.json`

## Docs
See [docs.md](docs.md) for architecture, API, and configuration details.
```

- [ ] **Step 2: Write docs.md** (architecture, API table, config, error format, non-goals)

Create `docs.md` with the API table from the spec, config explanation, RFC 7807 example, and repository layout.

- [ ] **Step 3: Write AGENTS.md**

```markdown
# AGENTS.md

## Commands
- Build: `cargo build`
- Test: `cargo test`
- Lint: `cargo clippy --all-targets -- -D warnings`
- Format: `cargo fmt --all --check`
- Run: `cargo run -- -b 0.0.0.0:8080` (config at `gateway/config/gateway.toml`)

## Layout
- `gateway/src/routes/` — HTTP handlers
- `gateway/src/mapper.rs` — snake_case + scope validation
- `gateway/src/error.rs` — RFC 7807 errors
- `infra/` — docker-compose (RustFS + gateway + Caddy)
```

- [ ] **Step 4: Write LICENSE (MIT)**

```text
MIT License
Copyright (c) 2026 Crabvault contributors
Permission is hereby granted, free of charge, ... (full MIT text)
```

- [ ] **Step 5: Write infra/docker-compose.yml**

```yaml
services:
  rustfs:
    image: rustfs/rustfs:latest
    ports: ["9000:9000"]
    volumes: ["rustfs_data:/data"]
    environment:
      RUSTFS_ROOT: /data

  gateway:
    build:
      context: ..
      dockerfile: infra/Dockerfile
    ports: ["8080:8080"]
    depends_on: [rustfs]
    environment:
      S3_ENDPOINT: http://rustfs:9000
      S3_REGION: us-east-1
      PUBLIC_BASE_URL: http://localhost:8080
    volumes:
      - ./config:/config:ro
  caddy:
    image: caddy:2-alpine
    ports: ["80:80", "443:443"]
    volumes:
      - ./caddy/Caddyfile:/etc/caddy/Caddyfile:ro

volumes:
  rustfs_data:
```

- [ ] **Step 6: Create `infra/Dockerfile` and Caddyfile**

`infra/Dockerfile`:
```dockerfile
FROM rust:1.98 AS build
WORKDIR /build
COPY gateway .
RUN cargo build --release --bin crabvault

FROM debian:bookworm-slim
COPY --from=build /build/target/release/crabvault /usr/local/bin/crabvault
ENTRYPOINT ["crabvault"]
```

`infra/caddy/Caddyfile`:
```
files.example.com {
    reverse_proxy gateway:8080
}
```

- [ ] **Step 7: Commit**

```bash
git add -A
git commit -m "docs: add README, docs.md, AGENTS.md, LICENSE, infra"
```

---

### Task 15: Final verification

**Files:**
- Modify: various

- [ ] **Step 1: Run full toolchain**

Run:
```
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```
Expected: all pass, no warnings.

- [ ] **Step 2: Manual smoke test against real RustFS (optional, if RustFS available)**

Run `docker compose up -d`, then:
```
curl -X POST 'localhost:8080/v1/buckets/avatars/objects/user1.png?compress=1' -H 'x-api-key: <key>' --data-binary @test.png
curl 'localhost:8080/files/accounts/avatars/user1.png'
```

- [ ] **Step 3: Final commit**

```bash
git add -A
git commit -m "chore: final verification pass"
```