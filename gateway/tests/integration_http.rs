//! HTTP-level integration tests that exercise the axum router without a live S3.
//! Only requests that fail *before* reaching S3 (auth/validation/scope) are covered;
//! happy-path S3 flows are validated against a real store in the smoke tests.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use crabvault_gateway::config::GatewayConfig;
use crabvault_gateway::rate_limit::AppLimiter;
use crabvault_gateway::routes;
use crabvault_gateway::state::AppState;
use http_body_util::BodyExt;
use tower::ServiceExt;

fn test_state() -> AppState {
    test_state_with_limiter(AppLimiter::new(600, 20))
}

fn test_state_with_limiter(limiter: AppLimiter) -> AppState {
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
        limiter,
        public_base_url: "http://test".to_string(),
    }
}

async fn send(req: Request<Body>) -> StatusCode {
    let app = routes::router_with_state(test_state());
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
async fn scalar_page_served() {
    let app = routes::router_with_state(test_state());
    let req = Request::builder()
        .method("GET")
        .uri("/scalar")
        .body(Body::empty())
        .unwrap();
    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("/openapi.json"));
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

#[tokio::test]
async fn error_response_uses_problem_json_and_request_instance() {
    let app = routes::router_with_state(test_state());
    let req = Request::builder()
        .method("GET")
        .uri("/v1/buckets/UPPER")
        .body(Body::empty())
        .unwrap();
    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        res.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/problem+json"
    );
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], 400);
    assert_eq!(json["instance"], "/v1/buckets/UPPER");
}

#[tokio::test]
async fn rate_limiter_returns_429_with_retry_after_and_skips_health() {
    let app = routes::router_with_state(test_state_with_limiter(AppLimiter::new(1, 0)));

    let first = Request::builder()
        .method("GET")
        .uri("/openapi.json")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(first).await.unwrap().status(),
        StatusCode::OK
    );

    let second = Request::builder()
        .method("GET")
        .uri("/openapi.json")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(second).await.unwrap();
    assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        res.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/problem+json"
    );
    let retry_after: u64 = res
        .headers()
        .get(header::RETRY_AFTER)
        .unwrap()
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=60).contains(&retry_after));
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["instance"], "/openapi.json");

    let health = Request::builder()
        .method("GET")
        .uri("/health")
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.oneshot(health).await.unwrap().status(), StatusCode::OK);
}
