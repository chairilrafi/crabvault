use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// A tiny fixed-window rate limiter. Tracks request counts within a rolling window;
/// shared across all clients. Simple, dependency-free, and easy to reason about.
#[derive(Debug, Clone)]
pub struct AppLimiter {
    capacity: u64,
    window: Duration,
    window_start: std::sync::Arc<std::sync::Mutex<Instant>>,
    count: std::sync::Arc<AtomicU64>,
}

impl AppLimiter {
    /// Allow up to `requests_per_minute` requests per 60-second window.
    pub fn new(requests_per_minute: u64, _burst: u64) -> Self {
        Self::with_window(requests_per_minute, Duration::from_secs(60))
    }

    /// Create a limiter with a custom fixed window duration.
    pub fn with_window(capacity: u64, window: Duration) -> Self {
        Self {
            capacity: capacity.max(1),
            window: window.max(Duration::from_secs(1)),
            window_start: std::sync::Arc::new(std::sync::Mutex::new(Instant::now())),
            count: std::sync::Arc::new(AtomicU64::new(0)),
        }
    }

    /// Try to take a permit. Returns `Ok(())` or a suggested retry-after duration.
    pub fn check(&self) -> Result<(), Duration> {
        let mut window_start = self.window_start.lock().unwrap();
        let now = Instant::now();
        let elapsed = now.duration_since(*window_start);
        if elapsed >= self.window {
            *window_start = now;
            self.count.store(0, Ordering::Relaxed);
        }
        let used = self.count.fetch_add(1, Ordering::Relaxed);
        if used >= self.capacity {
            let remaining = self.window.saturating_sub(elapsed);
            let retry_after_secs = remaining.as_secs().max(1);
            Err(Duration::from_secs(retry_after_secs))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_within_capacity() {
        let limiter = AppLimiter::new(2, 1);
        assert!(limiter.check().is_ok());
        assert!(limiter.check().is_ok());
        let retry = limiter.check().unwrap_err();
        assert!(retry.as_secs() >= 1 && retry.as_secs() <= 60);
    }
}
