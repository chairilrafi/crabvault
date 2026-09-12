use std::path::Path;

use anyhow::Context;
use axum::extract::DefaultBodyLimit;
use tokio::net::TcpListener;

use crabvault_gateway::config::GatewayConfig;
use crabvault_gateway::rate_limit::AppLimiter;
use crabvault_gateway::routes;
use crabvault_gateway::s3;
use crabvault_gateway::state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let config_path =
        std::env::var("CRABVAULT_CONFIG").unwrap_or_else(|_| "config/gateway.toml".to_string());
    let cfg = GatewayConfig::from_file(Path::new(&config_path))
        .map_err(|e| anyhow::anyhow!("failed to load config at {config_path}: {e}"))?;

    let s3_client = s3::client_from_env().await;

    let rps = std::env::var("RATE_LIMIT_REQUESTS_PER_MINUTE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(600);
    let burst = std::env::var("RATE_LIMIT_BURST")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(20);
    let limiter = AppLimiter::new(rps, burst);

    let public_base =
        std::env::var("PUBLIC_BASE_URL").unwrap_or_else(|_| format!("http://{}", cfg.bind_addr));

    let max_body = std::env::var("MAX_BODY_BYTES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(10 * 1024 * 1024);

    let state = AppState {
        config: std::sync::Arc::new(cfg.clone()),
        s3: s3_client,
        limiter,
        public_base_url: public_base,
    };

    let app = routes::router()
        .with_state(state)
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .layer(tower_http::cors::CorsLayer::permissive())
        .layer(DefaultBodyLimit::max(max_body));

    let bind = cfg.bind_addr.clone();
    let listener = TcpListener::bind(&bind)
        .await
        .with_context(|| format!("failed to bind {bind}"))?;

    tracing::info!(app_count = cfg.apps.len(), %bind, "crabvault listening");
    axum::serve(listener, app).await.context("server error")?;
    Ok(())
}
