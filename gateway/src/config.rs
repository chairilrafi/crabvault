use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

/// A registered application with its secret API key and allowed bucket scope.
#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    /// Human-readable app name, e.g. "accounts".
    pub name: String,
    /// API key sent in the `X-API-Key` header.
    pub api_key: String,
    /// Buckets (or bucket prefixes) this app may access. Empty means all.
    #[serde(default)]
    pub allowed_buckets: Vec<String>,
}

/// Top-level gateway configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct GatewayConfig {
    /// Binding address, e.g. "0.0.0.0:8080".
    #[serde(default = "default_bind_addr")]
    pub bind_addr: String,
    /// Prefix prepended to every object key stored in the backend.
    #[serde(default)]
    pub key_prefix: String,
    /// Apps registered with the gateway.
    #[serde(default)]
    pub apps: Vec<AppConfig>,
}

fn default_bind_addr() -> String {
    "0.0.0.0:8080".to_string()
}

impl GatewayConfig {
    /// Load configuration from a TOML file at `path`.
    /// If the file is absent, instantiate an empty config.
    pub fn from_file(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        if !path.exists() {
            return Ok(Self {
                bind_addr: default_bind_addr(),
                key_prefix: String::new(),
                apps: Vec::new(),
            });
        }
        let raw = std::fs::read_to_string(path)?;
        let cfg: GatewayConfig = toml::from_str(&raw)?;
        Ok(cfg)
    }

    /// Look up an app by API key.
    pub fn app_by_key(&self, key: &str) -> Option<&AppConfig> {
        self.apps.iter().find(|a| a.api_key == key)
    }

    /// App name -> allowed buckets map for scope validation.
    pub fn app_scopes(&self) -> HashMap<&str, &[String]> {
        self.apps
            .iter()
            .map(|a| (a.name.as_str(), a.allowed_buckets.as_slice()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_empty_config() {
        let cfg = GatewayConfig::from_file(Path::new("/nonexistent/path.toml")).unwrap();
        assert!(cfg.apps.is_empty());
        assert_eq!(cfg.bind_addr, "0.0.0.0:8080");
    }

    #[test]
    fn parses_apps_and_key_lookup() {
        let toml_str = r#"
bind_addr = "127.0.0.1:9999"
key_prefix = "p"

[[apps]]
name = "accounts"
api_key = "secret-a"
allowed_buckets = ["avatars"]

[[apps]]
name = "chat"
api_key = "secret-b"
"#;
        let cfg: GatewayConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(cfg.apps.len(), 2);
        assert!(cfg.app_by_key("secret-a").is_some());
        assert!(cfg.app_by_key("nope").is_none());
        let scopes = cfg.app_scopes();
        assert!(scopes["chat"].is_empty());
        assert_eq!(scopes["accounts"], &["avatars".to_string()]);
    }
}
