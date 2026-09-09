//! Live smoke test against a real S3-compatible store (RustFS).
//!
//! Skipped unless `CV_SMOKE_S3_ENDPOINT` is set, e.g.:
//!
//!   docker run -d --name cv-smoke-rustfs -p 9010:9000 -p 9011:9001 \
//!     -e RUSTFS_VOLUMES=/data/rustfs0 \
//!     -e RUSTFS_ACCESS_KEY=crabroot -e RUSTFS_SECRET_KEY=crabsecret123 \
//!     -e RUSTFS_UNSAFE_BYPASS_DISK_CHECK=true \
//!     -v cv_smoke_data:/data rustfs/rustfs:latest
//!
//!   CV_SMOKE_S3_ENDPOINT=http://localhost:9010 \
//!   S3_ACCESS_KEY=crabroot S3_SECRET_KEY=crabsecret123 \
//!   cargo test --test live_s3 -- --nocapture

use std::time::Duration;

use aws_sdk_s3::config::{Credentials, Region};
use aws_sdk_s3::Client;
use bytes::Bytes;

fn s3_client() -> Option<Client> {
    let endpoint = std::env::var("CV_SMOKE_S3_ENDPOINT").ok()?;
    let access = std::env::var("S3_ACCESS_KEY").unwrap_or_else(|_| "crabroot".into());
    let secret = std::env::var("S3_SECRET_KEY").unwrap_or_else(|_| "crabsecret123".into());
    let conf = aws_sdk_s3::config::Builder::new()
        .behavior_version(aws_config::BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .endpoint_url(endpoint)
        .force_path_style(true)
        .credentials_provider(Credentials::new(access, secret, None, None, "smoke"))
        .build();
    Some(Client::from_conf(conf))
}

fn bucket() -> String {
    std::env::var("CV_SMOKE_BUCKET").unwrap_or_else(|_| format!("cv-smoke-{}", std::process::id()))
}

#[tokio::test]
async fn roundtrip_against_live_store() {
    let Some(client) = s3_client() else {
        eprintln!("skipped: CV_SMOKE_S3_ENDPOINT not set");
        return;
    };
    let bucket = bucket();

    // Create the bucket; surface full error details if it fails.
    match client.create_bucket().bucket(&bucket).send().await {
        Ok(_) => eprintln!("created bucket {bucket}"),
        Err(e) => {
            // BucketAlreadyOwnedByYou is fine on re-run; anything else is a problem.
            if e.to_string().contains("BucketAlready") {
                eprintln!("bucket {bucket} already exists");
            } else {
                panic!("create_bucket failed: {e}");
            }
        }
    }

    // PutObject via the gateway's own helper functions.
    let key = "avatars/user_1.png";
    let body = Bytes::from(vec![137, 80, 78, 71, 1, 2, 3]); // fake png header
    let etag = crabvault_gateway::s3::put_object(&client, &bucket, key, body.clone())
        .await
        .expect("put_object should succeed");
    assert!(!etag.is_empty());

    // Head to confirm existence.
    crabvault_gateway::s3::head_object(&client, &bucket, key)
        .await
        .expect("head_object should succeed");

    // Get back and compare bytes.
    let fetched = crabvault_gateway::s3::get_object(&client, &bucket, key)
        .await
        .expect("get_object should succeed");
    assert_eq!(fetched.as_ref(), body.as_ref());

    // List finds it.
    let keys = crabvault_gateway::s3::list_objects(&client, &bucket, "avatars/")
        .await
        .expect("list should succeed");
    assert!(keys.iter().any(|k| k == key));

    // Delete and confirm gone (allow a short eventual-consistency delay).
    crabvault_gateway::s3::delete_object(&client, &bucket, key)
        .await
        .expect("delete should succeed");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(crabvault_gateway::s3::get_object(&client, &bucket, key)
        .await
        .is_err());
}
