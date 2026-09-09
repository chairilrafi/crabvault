use std::sync::Arc;

use aws_sdk_s3::Client;

use crate::config::GatewayConfig;
use crate::rate_limit::AppLimiter;

/// Shared state passed to all handlers.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<GatewayConfig>,
    pub s3: Client,
    pub limiter: AppLimiter,
    /// Public base URL used to build read URLs, e.g. "https://files.example.com".
    pub public_base_url: String,
}
