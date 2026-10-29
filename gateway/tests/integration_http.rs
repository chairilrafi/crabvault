//! HTTP-level integration tests that exercise the axum router without a live S3.
//! Only requests that fail *before* reaching S3 (auth/validation/scope) are covered;
//! happy-path S3 flows are validated against a real store in the smoke tests.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use crabvault_gateway::config::GatewayConfig;
use crabvault_gateway::rate_limit::AppLimiter;
use crabvault_gateway::routes;
use crabvault_gateway::state::AppState;
use tower::ServiceExt;

fn test_state() -> AppState {
    let raw = r#"
bind_addr = "127.0.0.1:0"
key_prefix = ""

[[apps]]
name = "accounts"
api_key = "secret-key"
allowed_buckets = ["avatars"]
"#;
    let cfg: GatewayConfig = toml::from_str(raw).unwrap();
    let s3 = aws_sdk_s3::Client::from_conf(
        aws_sdk_s3::config::Builder::new()
            .endpoint_url("http://127.0.0.1:1")
            .behavior_version(aws_config::BehaviorVersion::latest())
            .region(aws_sdk_s3::config::Region::new("us-east-1"))
            .build(),
    );
    AppState {
        config: Arc::new(cfg),
        s3,
        limiter: AppLimiter::new(600, 20),
        public_base_url: "http://test".to_string(),
    }
}

async fn send(req: Request<Body>) -> StatusCode {
    let app = routes::router().with_state(test_state());
    app.oneshot(req).await.unwrap().status()
}

#[tokio::test]
async fn upload_requires_api_key() {
    let req = Request::builder()
        .method("POST")
        .uri("/v1/buckets/avatars/objects/user_1.png")
        .header("content-type", "image/png")
        .body(Body::from(vec![1, 2, 3]))
        .unwrap();
    assert_eq!(send(req).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn upload_rejects_invalid_path_before_s3() {
    // "User" is one segment so it routes to the handler, but the mapper rejects
    // non-snake_case segments before any S3 call.
    let req = Request::builder()
        .method("POST")
        .uri("/v1/buckets/avatars/objects/User.png")
        .header("x-api-key", "secret-key")
        .header("content-type", "image/png")
        .body(Body::from(vec![1, 2, 3]))
        .unwrap();
    assert_eq!(send(req).await, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn path_traversal_does_not_route() {
    // Traversal attempts are rejected by the snake_case/path validator before any
    // S3 call. With wildcard object routes this surfaces as 400 (bad path), not 404.
    let req = Request::builder()
        .method("GET")
        .uri("/files/accounts/avatars/../evil.png")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(req).await, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn upload_rejects_bucket_outside_scope() {
    let req = Request::builder()
        .method("POST")
        .uri("/v1/buckets/attachments/objects/user_1.png")
        .header("x-api-key", "secret-key")
        .header("content-type", "image/png")
        .body(Body::from(vec![1, 2, 3]))
        .unwrap();
    assert_eq!(send(req).await, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn upload_rejects_invalid_bucket_name() {
    let req = Request::builder()
        .method("POST")
        .uri("/v1/buckets/Bad-Name/objects/user_1.png")
        .header("x-api-key", "secret-key")
        .body(Body::from(vec![1]))
        .unwrap();
    assert_eq!(send(req).await, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn list_rejects_invalid_bucket() {
    let req = Request::builder()
        .method("GET")
        .uri("/v1/buckets/UPPER")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(req).await, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn delete_requires_api_key() {
    let req = Request::builder()
        .method("DELETE")
        .uri("/v1/buckets/avatars/objects/user_1.png")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(req).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn openapi_served() {
    let req = Request::builder()
        .method("GET")
        .uri("/openapi.json")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(req).await, StatusCode::OK);
}

#[tokio::test]
async fn public_download_rejects_invalid_app_segment() {
    let req = Request::builder()
        .method("GET")
        .uri("/files/Not-App/avatars/evil.png")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(req).await, StatusCode::BAD_REQUEST);
}
