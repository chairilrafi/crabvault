use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;

use crate::error::ApiError;
use crate::mapper;
use crate::routes::types::ListResponse;
use crate::state::AppState;

/// Query parameters for listing objects.
#[derive(Debug, Deserialize)]
pub struct ListQuery {
    /// Only return keys starting with this prefix.
    #[serde(default)]
    pub prefix: Option<String>,
}

/// List object keys under a bucket (public read). Optionally filter by prefix.
pub async fn list(
    State(state): State<AppState>,
    Path(bucket): Path<String>,
    Query(query): Query<ListQuery>,
) -> Result<Json<ListResponse>, ApiError> {
    if !mapper::valid_bucket(&bucket) {
        return Err(ApiError::BadRequest(format!(
            "invalid bucket name: {bucket}"
        )));
    }
    let prefix = query.prefix.unwrap_or_default();
    if !prefix.is_empty() && !mapper::valid_object_path(&prefix) {
        return Err(ApiError::BadRequest(format!("invalid prefix: {prefix}")));
    }

    // Objects are stored under key_prefix + bucket/...; strip the prefix from the
    // returned keys so clients see logical (unprefixed) paths.
    let stored_prefix = if state.config.key_prefix.is_empty() {
        format!("{bucket}/")
    } else {
        format!(
            "{}/{bucket}/",
            state.config.key_prefix.trim_end_matches('/')
        )
    };
    let raw_prefix = if prefix.is_empty() {
        stored_prefix.clone()
    } else {
        format!("{stored_prefix}{prefix}")
    };

    let keys = crate::s3::list_objects(&state.s3, &bucket, &raw_prefix)
        .await
        .map_err(ApiError::Internal)?;

    let keys: Vec<String> = keys
        .into_iter()
        .filter_map(|k| k.strip_prefix(&stored_prefix).map(|s| s.to_string()))
        .filter(|s| prefix.is_empty() || s.starts_with(&prefix))
        .collect();

    // v1 does not paginate.
    let truncated = false;

    Ok(Json(ListResponse {
        bucket,
        keys,
        truncated,
    }))
}
