use axum::extract::{Path, State};
use axum::http::StatusCode;

use crate::auth::AuthenticatedApp;
use crate::error::ApiError;
use crate::mapper;
use crate::routes::scope;
use crate::state::AppState;

/// Delete an object. Requires `X-API-Key`.
#[utoipa::path(
    delete,
    path = "/v1/buckets/{bucket}/objects/{path}",
    responses(
        (status = 204, description = "Object deleted"),
        (status = 400, description = "Invalid bucket or path"),
        (status = 401, description = "Missing or invalid API key"),
        (status = 403, description = "Bucket outside app scope"),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    Path((bucket, path)): Path<(String, String)>,
    app: AuthenticatedApp,
) -> Result<StatusCode, ApiError> {
    if !mapper::valid_bucket(&bucket) {
        return Err(ApiError::BadRequest(format!(
            "invalid bucket name: {bucket}"
        )));
    }
    if !mapper::valid_object_path(&path) {
        return Err(ApiError::BadRequest(format!("invalid object path: {path}")));
    }
    scope::ensure_scope(&state.config, &app.name, &bucket).map_err(ApiError::Forbidden)?;

    let key = if state.config.key_prefix.is_empty() {
        format!("{bucket}/{path}")
    } else {
        format!(
            "{}/{bucket}/{path}",
            state.config.key_prefix.trim_end_matches('/')
        )
    };

    crate::s3::delete_object(&state.s3, &bucket, &key)
        .await
        .map_err(ApiError::Internal)?;

    Ok(StatusCode::NO_CONTENT)
}
