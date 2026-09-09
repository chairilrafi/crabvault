use crate::config::GatewayConfig;

/// Reject an operation if the app does not own `bucket`. Returns `Ok(())` when allowed.
pub fn ensure_scope(config: &GatewayConfig, app_name: &str, bucket: &str) -> Result<(), String> {
    let allowed = config
        .app_scopes()
        .get(app_name)
        .copied()
        .unwrap_or(&[]);
    if crate::mapper::app_allows_bucket(allowed, bucket) {
        Ok(())
    } else {
        Err(format!("app '{app_name}' cannot access bucket '{bucket}'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> GatewayConfig {
        let raw = r#"
[[apps]]
name = "accounts"
api_key = "k1"
allowed_buckets = ["avatars", "documents/*"]
"#;
        toml::from_str(raw).unwrap()
    }

    #[test]
    fn allows_within_scope() {
        let cfg = config();
        assert!(ensure_scope(&cfg, "accounts", "avatars").is_ok());
        assert!(ensure_scope(&cfg, "accounts", "documents/2026").is_ok());
    }

    #[test]
    fn rejects_outside_scope() {
        let cfg = config();
        let err = ensure_scope(&cfg, "accounts", "attachments").unwrap_err();
        assert!(err.contains("cannot access"));
    }
}