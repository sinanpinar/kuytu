//! The story cache: published list pages and story details live in Redis for a minute.
//!
//! Only **published** data is cached. A draft, a rejected story or a queue payload is never stored,
//! because the cache has no viewer: a cached 404 or a cached staff-only view would be served to
//! everyone who asks next.
//!
//! Invalidation is explicit at every write that can change a public page: a decision, a submit, an
//! edit, a delete or a taxonomy change. The TTL is the backstop, not the mechanism.
//!
//! **`CACHE_ENABLED` and `CACHE_TTL_SECONDS` are read** (ADR-101). They had been parsed into
//! `Config` since the port and never consulted, while the TTL was a hard-coded 60 — so an operator
//! who switched the cache off in `.env` still got cached pages, and one who changed the TTL got
//! nothing. An explicitly disabled cache is not merely short-lived: [`CachePolicy::get`] misses and
//! [`CachePolicy::set`] writes nothing, so the switch also stops the writes.

use redis::AsyncCommands;
use serde_json::Value;

/// The key prefixes the story service owns.
const LIST_PREFIX: &str = "stories:list:";
const DETAIL_PREFIX: &str = "stories:detail:";

/// How the story cache behaves for this process (`CACHE_ENABLED` / `CACHE_TTL_SECONDS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CachePolicy {
    pub enabled: bool,
    pub ttl_seconds: u64,
}

impl CachePolicy {
    /// A policy from two plain values, with the TTL clamped.
    ///
    /// A TTL of `0` would make every entry expire immediately and silently turn the cache into a
    /// write-and-delete on every page view, so it is raised to one second; **disabling the cache is
    /// `CACHE_ENABLED=0`, not a zero TTL.**
    pub fn new(enabled: bool, ttl_seconds: u64) -> Self {
        Self {
            enabled,
            ttl_seconds: ttl_seconds.max(1),
        }
    }

    /// Read the policy from the environment configuration (`CACHE_ENABLED`, `CACHE_TTL_SECONDS`).
    pub fn from_config(config: &kuytu_core::config::Config) -> Self {
        Self::new(config.cache_enabled, config.cache_ttl_seconds)
    }

    /// Whether this policy reads and writes the cache at all.
    pub fn active(self) -> bool {
        self.enabled
    }
}

/// The cache switched off: what a caller that must see fresh data asks for.
impl Default for CachePolicy {
    fn default() -> Self {
        Self::new(false, 1)
    }
}

/// The key of one listing page.
pub fn list_key(
    skip: u64,
    limit: u64,
    query: Option<&str>,
    category_ids: &[i64],
    tag_slugs: &[String],
    sort: &str,
) -> String {
    let mut parts = vec![format!("skip={skip}"), format!("limit={limit}")];
    if let Some(query) = query.filter(|value| !value.trim().is_empty()) {
        parts.push(format!("q={query}"));
    }
    if !category_ids.is_empty() {
        parts.push(format!(
            "cat={}",
            category_ids
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    if !tag_slugs.is_empty() {
        parts.push(format!("tag={}", tag_slugs.join(",")));
    }
    parts.push(format!("sort={sort}"));
    format!("{LIST_PREFIX}{}", parts.join("|"))
}

/// The key of one story's detail payload.
pub fn detail_key(story_id: i64) -> String {
    format!("{DETAIL_PREFIX}{story_id}")
}

/// Read one cached document; `None` on a miss, on a disabled cache, and on a Redis failure.
pub async fn get(
    policy: CachePolicy,
    redis: &mut ::redis::aio::ConnectionManager,
    key: &str,
) -> Option<Value> {
    if !policy.active() {
        return None;
    }
    let raw: Result<Option<String>, _> = redis.get(key).await;
    raw.ok()
        .flatten()
        .and_then(|value| serde_json::from_str::<Value>(&value).ok())
}

/// Store one document with the configured TTL; a disabled cache and a Redis failure are no-ops.
pub async fn set(
    policy: CachePolicy,
    redis: &mut ::redis::aio::ConnectionManager,
    key: &str,
    value: &Value,
) {
    if !policy.active() {
        return;
    }
    let Ok(raw) = serde_json::to_string(value) else {
        return;
    };
    let _: Result<(), _> = redis.set_ex(key, raw, policy.ttl_seconds).await;
}

/// Drop one story's detail entry and every cached list page.
pub async fn invalidate_story(redis: &mut ::redis::aio::ConnectionManager, story_id: i64) {
    let _: Result<usize, _> = redis.del(detail_key(story_id)).await;
    invalidate_lists(redis).await;
}

/// Drop one story's detail entry, leaving the list pages alone.
///
/// Used by the social toggles (ADR-136): the detail payload now carries the like and favourite
/// counters, and a reader who just clicked should see their own click reflected. The list pages
/// stay cached — flushing the catalogue on every like would turn the cache off in practice — so a
/// card's counter can lag by the list TTL (60 s by default).
pub async fn invalidate_detail(redis: &mut ::redis::aio::ConnectionManager, story_id: i64) {
    let _: Result<usize, _> = redis.del(detail_key(story_id)).await;
}

/// Drop every story cache entry.
///
/// Used by a taxonomy change, which can touch an unbounded set of stories at once: the honest
/// alternative is one `detail` lookup per affected id, and a detach can name thousands.
pub async fn invalidate_all(redis: &mut ::redis::aio::ConnectionManager) {
    invalidate_lists(redis).await;
    let pattern = format!("{DETAIL_PREFIX}*");
    let keys = scan_keys(redis, &pattern).await;
    if !keys.is_empty() {
        let _: Result<usize, _> = redis.del(&keys).await;
    }
}

/// Drop every cached listing page.
pub async fn invalidate_lists(redis: &mut ::redis::aio::ConnectionManager) {
    let pattern = format!("{LIST_PREFIX}*");
    let keys = scan_keys(redis, &pattern).await;
    if keys.is_empty() {
        return;
    }
    let _: Result<usize, _> = redis.del(&keys).await;
}

/// `SCAN` every key matching a pattern (never `KEYS`, which blocks the server).
async fn scan_keys(redis: &mut ::redis::aio::ConnectionManager, pattern: &str) -> Vec<String> {
    let mut cursor: u64 = 0;
    let mut found = Vec::new();
    loop {
        let page: Result<(u64, Vec<String>), _> = ::redis::cmd("SCAN")
            .arg(cursor)
            .arg("MATCH")
            .arg(pattern)
            .arg("COUNT")
            .arg(200)
            .query_async(redis)
            .await;
        let Ok((next, keys)) = page else {
            return found;
        };
        found.extend(keys);
        if next == 0 {
            return found;
        }
        cursor = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listing_key_is_stable_and_readable() {
        let key = list_key(0, 5, None, &[], &[], "newest");
        assert_eq!(key, "stories:list:skip=0|limit=5|sort=newest");
        assert_eq!(
            list_key(
                20,
                10,
                Some("rain"),
                &[2, 3],
                &["noir".to_owned()],
                "popular"
            ),
            "stories:list:skip=20|limit=10|q=rain|cat=2,3|tag=noir|sort=popular"
        );
    }

    #[test]
    fn a_detail_key_is_the_documented_shape() {
        assert_eq!(detail_key(42), "stories:detail:42");
    }

    /// `CACHE_TTL_SECONDS` was parsed and never read: the TTL was a hard-coded 60 (ADR-101). The
    /// policy now carries the configured value through to `SETEX`.
    #[test]
    fn the_ttl_is_the_configured_one_not_sixty() {
        assert_eq!(CachePolicy::new(true, 42).ttl_seconds, 42);
        assert_eq!(CachePolicy::new(true, 600).ttl_seconds, 600);
    }

    /// A zero TTL would make every write expire instantly. It is clamped rather than accepted, and
    /// switching the cache off is `enabled: false`.
    #[test]
    fn a_zero_ttl_is_clamped_and_does_not_disable_the_cache() {
        let policy = CachePolicy::new(true, 0);
        assert_eq!(policy.ttl_seconds, 1);
        assert!(policy.active());

        let off = CachePolicy::new(false, 60);
        assert!(!off.active());
    }

    /// The default is "no cache": a caller that asks for `Default` must never be surprised by a hit.
    #[test]
    fn the_default_policy_is_switched_off() {
        assert!(!CachePolicy::default().active());
    }
}
