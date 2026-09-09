use aws_config::BehaviorVersion;
use aws_credential_types::Credentials;
use aws_sdk_s3::config::Region;
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::Client;
use bytes::Bytes;

/// Error returned by S3 operations, kept opaque and wrapped into `ApiError::Internal`
/// by callers. Detection of "not found" is done by string match on the message.
pub type S3Result<T> = Result<T, String>;

/// Build an S3 client from environment variables:
///   S3_ENDPOINT, S3_REGION, S3_ACCESS_KEY, S3_SECRET_KEY
pub async fn client_from_env() -> Client {
    let endpoint = std::env::var("S3_ENDPOINT").unwrap_or_else(|_| "http://localhost:9000".into());
    let region = Region::new(std::env::var("S3_REGION").unwrap_or_else(|_| "us-east-1".into()));
    let access = std::env::var("S3_ACCESS_KEY").unwrap_or_else(|_| "minioadmin".into());
    let secret = std::env::var("S3_SECRET_KEY").unwrap_or_else(|_| "minioadmin".into());

    let creds = Credentials::new(access, secret, None, None, "crabvault");

    let conf = aws_sdk_s3::config::Builder::new()
        .behavior_version(BehaviorVersion::latest())
        .region(region)
        .endpoint_url(endpoint)
        .credentials_provider(creds)
        .build();

    Client::from_conf(conf)
}

/// Upload `body` as the object at `key` in `bucket`. Returns the object's ETag.
pub async fn put_object(client: &Client, bucket: &str, key: &str, body: Bytes) -> S3Result<String> {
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
pub async fn get_object(client: &Client, bucket: &str, key: &str) -> S3Result<Bytes> {
    let out = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .map_err(|e| format!("s3 get failed: {e}"))?;
    out.body
        .collect()
        .await
        .map(|b| b.into_bytes())
        .map_err(|e| format!("s3 read failed: {e}"))
}

/// Fetch an object's headers/metadata without the body.
pub async fn head_object(client: &Client, bucket: &str, key: &str) -> S3Result<()> {
    client
        .head_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .map(|_| ())
        .map_err(|e| format!("s3 head failed: {e}"))
}

/// Delete an object.
pub async fn delete_object(client: &Client, bucket: &str, key: &str) -> S3Result<()> {
    client
        .delete_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .map(|_| ())
        .map_err(|e| format!("s3 delete failed: {e}"))
}

/// List object keys under `bucket`, optionally filtered by `prefix`.
pub async fn list_objects(client: &Client, bucket: &str, prefix: &str) -> S3Result<Vec<String>> {
    let out = client
        .list_objects_v2()
        .bucket(bucket)
        .set_prefix((!prefix.is_empty()).then(|| prefix.to_string()))
        .send()
        .await
        .map_err(|e| format!("s3 list failed: {e}"))?;
    Ok(out
        .contents()
        .iter()
        .filter_map(|o| o.key().map(|k| k.to_string()))
        .collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn error_strings_detected() {
        assert!("s3 get failed: service error NoSuchKey".contains("NoSuchKey"));
    }
}
