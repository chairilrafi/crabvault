use serde::Serialize;
use utoipa::ToSchema;

/// Response shape returned by a successful upload.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UploadResponse {
    /// Public URL to fetch the object.
    pub url: String,
    /// Number of bytes stored (after optional compression).
    pub size: u64,
    /// Content type provided at upload time.
    pub content_type: String,
    /// ETag returned by the object store.
    pub etag: String,
    /// Whether the object was gzip-compressed at rest.
    pub compressed: bool,
}

/// Response shape returned by listing objects.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListResponse {
    pub bucket: String,
    pub keys: Vec<String>,
    pub truncated: bool,
}
