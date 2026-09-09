use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// A tiny fixed-window rate limiter. Tracks request counts per second in a window;
/// shared across all clients. Simple, dependency-free, and easy to reason about.
#[derive(Debug, Clone)]
pub struct AppLimiter {
    capacity: u64,
    window_start: std::sync::Arc<std::sync::Mutex<Instant>>,
    count: std::sync::Arc<AtomicU64>,
}

impl AppLimiter {
    /// Allow up to `requests_per_second` requests per rolling window.
    pub fn new(requests_per_second: u64, _burst: u64) -> Self {
        Self {
            capacity: requests_per_second.max(1),
            window_start: std::sync::Arc::new(std::sync::Mutex::new(Instant::now())),
            count: std::sync::Arc::new(AtomicU64::new(0)),
        }
    }

    /// Try to take a permit. Returns `Ok(())` or a suggested retry-after duration.
    pub fn check(&self) -> Result<(), Duration> {
        let mut window = self.window_start.lock().unwrap();
        let now = Instant::now();
        if now.duration_since(*window) >= Duration::from_secs(1) {
            *window = now;
            self.count.store(0, Ordering::Relaxed);
        }
        let used = self.count.fetch_add(1, Ordering::Relaxed);
        if used >= self.capacity {
            Err(Duration::from_secs(1))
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
        assert!(limiter.check().is_err());
    }
}
