pub mod delete;
pub mod download;
pub mod list;
pub mod scope;
pub mod types;
pub mod upload;

use axum::routing::{get, post};
use axum::Router;

use crate::state::AppState;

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
        .route("/files/{app}/{bucket}/{path}", get(download::public_download))
}