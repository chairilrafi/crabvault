use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use crate::config::GatewayConfig;
use crate::error::ApiError;
use crate::state::AppState;

/// Header carrying the per-app API key.
pub const API_KEY_HEADER: &str = "x-api-key";

/// A validated app identity extracted from a request.
#[derive(Debug, Clone)]
pub struct AuthenticatedApp {
    pub name: String,
}

/// Return the app configured under `key`, if any.
pub fn app_by_key(config: &GatewayConfig, key: &str) -> Option<crate::config::AppConfig> {
    config.app_by_key(key).cloned()
}

impl FromRequestParts<AppState> for AuthenticatedApp {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let key = parts
            .headers
            .get(API_KEY_HEADER)
            .and_then(|v| v.to_str().ok())
            .ok_or(ApiError::Unauthorized)?;

        let app = state
            .config
            .app_by_key(key)
            .ok_or(ApiError::Unauthorized)?;

        Ok(AuthenticatedApp {
            name: app.name.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_key_header_name_is_lowercase() {
        assert_eq!(API_KEY_HEADER, "x-api-key");
    }

    #[test]
    fn app_by_key_finds_configured_app() {
        let toml_str = r#"
[[apps]]
name = "accounts"
api_key = "k1"
allowed_buckets = ["avatars"]
"#;
        let cfg: GatewayConfig = toml::from_str(toml_str).unwrap();
        let app = app_by_key(&cfg, "k1").unwrap();
        assert_eq!(app.name, "accounts");
        assert!(app_by_key(&cfg, "bad").is_none());
    }
}