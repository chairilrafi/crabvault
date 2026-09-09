use aws_config::BehaviorVersion;
use aws_credential_types::Credentials;
use aws_sdk_s3::config::Region;
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::Client;
use bytes::Bytes;

/// Error returned by S3 operations, classified enough for the gateway to map
/// not-found responses onto a 404 instead of a 500.
#[derive(Debug)]
pub enum S3Error {
    /// Object or bucket does not exist.
    NotFound,
    /// Anything else, kept opaque.
    Other(String),
}

impl std::fmt::Display for S3Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(f, "not found"),
            Self::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for S3Error {}

fn classify<E>(e: &aws_sdk_s3::error::SdkError<E>, bucket: &str, key: &str) -> S3Error
where
    E: aws_smithy_types::error::metadata::ProvideErrorMetadata,
{
    // The typed code is a reliable signal on MinIO / RustFS style stores.
    if let Some(se) = e.as_service_error() {
        if let Some(code) = se.meta().code() {
            if matches!(
                code,
                "NoSuchKey" | "NoSuchBucket" | "NotFound" | "NoSuchObject" | "404"
            ) {
                return S3Error::NotFound;
            }
        }
    }
    // Fallback: some stores report not-found with a textual code/message only.
    let msg = format!("s3 error on {bucket}/{key}: {e}");
    if msg.contains("NoSuchKey")
        || msg.contains("NoSuchBucket")
        || msg.contains("NotFound")
        || msg.contains("not found")
    {
        S3Error::NotFound
    } else {
        S3Error::Other(msg)
    }
}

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
        .force_path_style(true)
        .credentials_provider(creds)
        .build();

    Client::from_conf(conf)
}

/// Upload `body` as the object at `key` in `bucket`. Returns the object's ETag.
pub async fn put_object(
    client: &Client,
    bucket: &str,
    key: &str,
    body: Bytes,
) -> Result<String, S3Error> {
    client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(ByteStream::from(body))
        .send()
        .await
        .map(|res| res.e_tag().map(|e| e.to_string()).unwrap_or_default())
        .map_err(|e| classify(&e, bucket, key))
}

/// Fetch an object's raw bytes.
pub async fn get_object(client: &Client, bucket: &str, key: &str) -> Result<Bytes, S3Error> {
    let out = client
        .get_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .map_err(|e| classify(&e, bucket, key))?;
    out.body
        .collect()
        .await
        .map(|b| b.into_bytes())
        .map_err(|e| S3Error::Other(format!("s3 read failed on {bucket}/{key}: {e}")))
}

/// Fetch an object's headers without the body.
pub async fn head_object(client: &Client, bucket: &str, key: &str) -> Result<(), S3Error> {
    client
        .head_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .map(|_| ())
        .map_err(|e| classify(&e, bucket, key))
}

/// Delete an object.
pub async fn delete_object(client: &Client, bucket: &str, key: &str) -> Result<(), S3Error> {
    client
        .delete_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .map(|_| ())
        .map_err(|e| classify(&e, bucket, key))
}

/// List object keys under `bucket`, optionally filtered by `prefix`.
pub async fn list_objects(
    client: &Client,
    bucket: &str,
    prefix: &str,
) -> Result<Vec<String>, S3Error> {
    let out = client
        .list_objects_v2()
        .bucket(bucket)
        .set_prefix((!prefix.is_empty()).then(|| prefix.to_string()))
        .send()
        .await
        .map_err(|e| classify(&e, bucket, prefix))?;
    Ok(out
        .contents()
        .iter()
        .filter_map(|o| o.key().map(|k| k.to_string()))
        .collect())
}
