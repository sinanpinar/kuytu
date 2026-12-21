//! Redis sliding-window rate limiting.
//!
//! Identical to `app/core/rate_limit_core.py`: a sorted set per bucket, trimmed to the window,
//! scored by the request timestamp in seconds, keyed `ratelimit:{prefix}:{identifier}` with the
//! identifier being `{client_ip}:{path}`. The key shape matters beyond aesthetics — the test
//! suite clears `ratelimit:*` before every test, and the BFF's own limiter uses the same layout.
//!
//! Two behaviours are inherited deliberately:
//!
//! * **fail open** — a Redis error means "no limiting", never a 500, because the limiter is a
//!   protection and not a correctness requirement;
//! * **count before adding** — the pipeline reads `ZCARD` before `ZADD`, so the request that
//!   fills the window is the last one allowed.

use std::time::{SystemTime, UNIX_EPOCH};

use redis::aio::ConnectionManager;

use crate::crypto::CryptoError;
#[cfg(test)]
use redis::AsyncCommands;

/// The outcome of one limiter check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitResult {
    pub allowed: bool,
    pub limit: u64,
    pub remaining: u64,
    pub reset_after: u64,
}

/// One bucket: a prefix (the endpoint group), a ceiling and a window.
#[derive(Debug, Clone)]
pub struct RateLimiter {
    pub key_prefix: String,
    pub max_requests: u64,
    pub window_seconds: u64,
}

impl RateLimiter {
    /// Build a bucket. A zero ceiling or window would silently disable the limiter, so both are
    /// rejected — an administrator typo must not turn the gate off.
    pub fn new(
        key_prefix: impl Into<String>,
        max_requests: u64,
        window_seconds: u64,
    ) -> Option<Self> {
        if max_requests < 1 || window_seconds < 1 {
            return None;
        }
        Some(Self {
            key_prefix: key_prefix.into(),
            max_requests,
            window_seconds,
        })
    }

    /// The Redis key for one identifier.
    pub fn key(&self, identifier: &str) -> String {
        format!("ratelimit:{}:{}", self.key_prefix, identifier)
    }

    /// Record one request and report whether it is within the limit.
    pub async fn check(
        &self,
        connection: &mut ConnectionManager,
        identifier: &str,
    ) -> Result<RateLimitResult, redis::RedisError> {
        let key = self.key(identifier);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs_f64())
            .unwrap_or(0.0);
        let window_start = now - self.window_seconds as f64;
        let member = format!("{now:.6}:{}", uuid::Uuid::new_v4().simple());

        // Explicit commands rather than the typed helpers: the Python implementation issues
        // exactly these four in one transaction, and the reply tuple stays stable this way.
        // ZREMRANGEBYSCORE, ZCARD, ZADD, EXPIRE — the count is read *before* this request is
        // added, so the request that fills the window is the last one allowed.
        let outcome: Result<(i64, i64, i64, i64), redis::RedisError> = redis::pipe()
            .atomic()
            .cmd("ZREMRANGEBYSCORE")
            .arg(&key)
            .arg(0)
            .arg(window_start)
            .cmd("ZCARD")
            .arg(&key)
            .cmd("ZADD")
            .arg(&key)
            .arg(now)
            .arg(&member)
            .cmd("EXPIRE")
            .arg(&key)
            .arg((self.window_seconds * 2) as i64)
            .query_async(connection)
            .await;

        let (_, count, _, _) = outcome?;
        let count = count.max(0) as u64;
        Ok(RateLimitResult {
            allowed: count < self.max_requests,
            limit: self.max_requests,
            remaining: self.max_requests.saturating_sub(count + 1),
            reset_after: self.window_seconds,
        })
    }
}

/// The `Retry-After`/`X-RateLimit-*` header values one check produces.
pub fn rate_limit_headers(result: &RateLimitResult) -> Vec<(String, String)> {
    vec![
        ("X-RateLimit-Limit".to_owned(), result.limit.to_string()),
        (
            "X-RateLimit-Remaining".to_owned(),
            result.remaining.to_string(),
        ),
        (
            "X-RateLimit-Reset".to_owned(),
            result.reset_after.to_string(),
        ),
    ]
}

/// A random, sortable member value. Exposed for tests that need to seed a bucket.
pub fn unique_member() -> Result<String, CryptoError> {
    crate::crypto::generate_token(8)
}

/// Helper used only by tests: seed `count` members into a bucket.
#[cfg(test)]
pub async fn seed_bucket(
    connection: &mut ConnectionManager,
    key: &str,
    count: usize,
) -> Result<(), redis::RedisError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64())
        .unwrap_or(0.0);
    for index in 0..count {
        connection
            .zadd::<_, _, _, ()>(key, format!("seed-{index}"), now)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_limit_or_window_is_refused() {
        assert!(RateLimiter::new("login", 0, 60).is_none());
        assert!(RateLimiter::new("login", 5, 0).is_none());
        assert!(RateLimiter::new("login", 5, 60).is_some());
    }

    #[test]
    fn the_key_layout_matches_the_python_application() {
        let limiter = RateLimiter::new("login", 5, 60).expect("valid");
        assert_eq!(
            limiter.key("1.2.3.4:/api/v1/auth/login"),
            "ratelimit:login:1.2.3.4:/api/v1/auth/login"
        );
    }

    #[test]
    fn the_headers_use_the_documented_names() {
        let result = RateLimitResult {
            allowed: true,
            limit: 60,
            remaining: 59,
            reset_after: 60,
        };
        let headers = rate_limit_headers(&result);
        let names: Vec<&str> = headers.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "X-RateLimit-Limit",
                "X-RateLimit-Remaining",
                "X-RateLimit-Reset"
            ]
        );
    }
}
