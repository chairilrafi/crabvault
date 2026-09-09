pub mod delete;
pub mod download;
pub mod list;
pub mod scope;
pub mod types;
pub mod upload;

use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::Router;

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

/// Build the application router with all endpoints.
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/v1/buckets/{bucket}/objects/{path}",
            post(upload::upload)
                .get(download::download)
                .delete(delete::delete),
        )
        .route("/v1/buckets/{bucket}", get(list::list))
        .route(
            "/files/{app}/{bucket}/{path}",
            get(download::public_download),
        )
        .route("/openapi.json", get(openapi_json))
        .route("/docs", get(docs_page))
}
