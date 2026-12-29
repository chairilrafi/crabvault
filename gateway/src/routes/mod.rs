pub mod delete;
pub mod download;
pub mod list;
pub mod scope;
pub mod types;
pub mod upload;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;

use crate::error::ApiError;
use crate::state::AppState;

/// Serve the OpenAPI JSON spec.
pub async fn openapi_json() -> impl axum::response::IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        crate::docs::spec_json(),
    )
}

/// Serve a small HTML landing page.
pub async fn docs_page() -> impl axum::response::IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        crate::docs::docs_html(),
    )
}

/// Serve the interactive Scalar API reference page.
pub async fn scalar_page() -> impl axum::response::IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        crate::docs::scalar_html(),
    )
}

/// Liveness probe. Returns 200 with a small JSON body once the server is up.
pub async fn health() -> impl axum::response::IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        r#"{"status":"ok"}"#,
    )
}

/// Build the application router with all endpoints (without stateful middleware).
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route(
            "/v1/buckets/{bucket}/objects/{*path}",
            post(upload::upload)
                .get(download::download)
                .delete(delete::delete),
        )
        .route("/v1/buckets/{bucket}", get(list::list))
        .route(
            "/files/{app}/{bucket}/{*path}",
            get(download::public_download),
        )
        .route("/openapi.json", get(openapi_json))
        .route("/docs", get(docs_page))
        .route("/scalar", get(scalar_page))
}

/// Build the full application router with rate limiting and RFC 7807 `instance` patching.
pub fn router_with_state(state: AppState) -> Router {
    router()
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            rate_limit_middleware,
        ))
        .route_layer(middleware::from_fn(problem_instance_middleware))
        .with_state(state)
}

async fn rate_limit_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    if req.uri().path() == "/health" {
        return next.run(req).await;
    }
    match state.limiter.check() {
        Ok(()) => next.run(req).await,
        Err(retry_after) => ApiError::TooManyRequests(retry_after.as_secs().max(1)).into_response(),
    }
}

async fn problem_instance_middleware(req: Request, next: Next) -> Response {
    let instance = req.uri().path().to_string();
    let res = next.run(req).await;
    let is_problem = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.starts_with("application/problem+json"));
    if !is_problem {
        return res;
    }

    let (parts, body) = res.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 64 * 1024).await else {
        return Response::from_parts(parts, Body::empty());
    };
    let Ok(mut doc) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    if doc.get("instance").and_then(|v| v.as_str()) == Some("unknown") {
        doc["instance"] = serde_json::Value::String(instance);
    }
    let patched = serde_json::to_vec(&doc).unwrap_or_else(|_| bytes.to_vec());
    let mut parts = parts;
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(patched))
}
