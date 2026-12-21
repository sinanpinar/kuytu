//! Outbound event delivery — the worker's half of the automation outbox (ADR-061).
//!
//! The API writes events inside the same transaction as the business change; this module is the
//! only place that ever *sends* them. The contract with n8n is fixed by the Python implementation
//! and must not drift, because a receiver verifies the signature over the exact bytes:
//!
//! * body: compact JSON, keys sorted recursively, UTF-8, no trailing newline;
//! * header `X-Webhook-Signature`: `sha256=<hex>` HMAC-SHA256 of that body;
//! * headers `X-Event-Id`, `X-Event-Type`, `X-Webhook-Timestamp`, `User-Agent: Kuytu-Outbox/1`;
//! * any 2xx is delivered; anything else burns one attempt and schedules a jittered backoff.
//!
//! The claim **commits before the network call**, so a slow receiver never holds a row lock — and
//! the row is moved to `processing` in that same commit, so a second dispatcher cannot pick it up
//! (ADR-121). A row whose lease expires (a dispatcher that died mid-delivery) is returned to the
//! queue by [`outbox_repo::reclaim_expired`] at the start of every run.

use std::collections::BTreeMap;

use kuytu_core::config::Config;
use kuytu_core::error::ApiError;
use serde_json::{Value, json};
use sqlx::MySqlPool;

use crate::repo::outbox as outbox_repo;
use crate::service::integration_settings;

/// Exponential backoff: the first retry waits ~30 s, the cap is an hour.
pub const BACKOFF_BASE_SECONDS: i64 = 30;
/// See [`BACKOFF_BASE_SECONDS`].
pub const BACKOFF_CAP_SECONDS: i64 = 3_600;
/// Up to 30 % extra, so a herd of failed events does not retry in lockstep.
pub const BACKOFF_JITTER: f64 = 0.3;
/// Delivered events are dropped after this many days; dead ones are kept for the incident trail.
pub const PRUNE_AFTER_DAYS: i64 = 30;

/// `sha256=<hex>` HMAC of the raw body — the value sent in `X-Webhook-Signature`.
pub fn sign_body(secret: &str, body: &[u8]) -> String {
    format!("sha256={}", crate::service::order::sign(secret, body))
}

/// The exact bytes that get signed: compact JSON with keys sorted at every level.
///
/// `serde_json` keeps insertion order in this workspace (`preserve_order` is on so responses match
/// Python key for key), so the sort has to be explicit here — a receiver recomputing the signature
/// from its own parser would otherwise disagree.
pub fn canonical_json(value: &Value) -> Vec<u8> {
    fn sorted(value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                let ordered: BTreeMap<&str, Value> = map
                    .iter()
                    .map(|(key, inner)| (key.as_str(), sorted(inner)))
                    .collect();
                let mut out = serde_json::Map::new();
                for (key, inner) in ordered {
                    out.insert(key.to_owned(), inner);
                }
                Value::Object(out)
            }
            Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_vec(&sorted(value)).unwrap_or_else(|_| b"{}".to_vec())
}

/// Delay before the next attempt: exponential, capped, jittered.
///
/// `attempt` is one-based (the attempt that just failed), matching the Python helper.
pub fn backoff_delay(attempt: i64) -> chrono::Duration {
    let exponent = (attempt.max(1) - 1).min(20);
    let base = BACKOFF_BASE_SECONDS.saturating_mul(1_i64 << exponent);
    let capped = base.min(BACKOFF_CAP_SECONDS);
    // A deterministic "jitter" is enough: the purpose is to break up a retry herd, not to be
    // unpredictable. Deriving it from the attempt keeps the function pure and unit-testable.
    let jitter = 1.0 + BACKOFF_JITTER * (f64::from((attempt % 7) as u32) / 7.0);
    let seconds = (capped as f64 * jitter).round() as i64;
    chrono::Duration::seconds(seconds.clamp(1, BACKOFF_CAP_SECONDS * 2))
}

/// What one dispatch run did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DispatchSummary {
    pub claimed: i64,
    pub delivered: i64,
    pub failed: i64,
    /// Rows whose previous claim expired before it finished (a dispatcher died mid-delivery).
    pub reclaimed: i64,
}

/// Deliver up to `limit` due events to n8n; the worker cron calls this every 15 s.
///
/// A disabled integration returns an empty summary instead of an error: switching automation off
/// must stop delivery without filling the log with failures. One bad event never stops the batch —
/// its failure is counted and the next event is still attempted.
pub async fn dispatch_due(
    pool: &MySqlPool,
    config: &Config,
    limit: Option<u32>,
) -> Result<DispatchSummary, ApiError> {
    let values = integration_settings::values(pool, config, "n8n").await?;
    let enabled = values.get("enabled").is_some_and(|value| value == "true");
    if !enabled {
        return Ok(DispatchSummary::default());
    }
    // Before claiming: a dispatcher that died holds a lease nobody can complete.
    let reclaimed = outbox_repo::reclaim_expired(pool)
        .await
        .map_err(ApiError::internal)?;
    if reclaimed > 0 {
        tracing::warn!(reclaimed, "outbox claims expired; returned to the queue");
    }
    let batch =
        limit.unwrap_or_else(|| value_int(&values, "delivery_batch_size", 50).max(1) as u32);
    let claimed = outbox_repo::claim_due(pool, batch)
        .await
        .map_err(ApiError::internal)?;

    let http = reqwest::Client::new();
    let timeout = std::time::Duration::from_secs(
        value_int(&values, "delivery_timeout_seconds", 10).clamp(1, 120) as u64,
    );
    let max_attempts = value_int(&values, "delivery_max_attempts", 8).max(1);
    let secret = values.get("webhook_secret").cloned().unwrap_or_default();

    let mut summary = DispatchSummary {
        claimed: claimed.len() as i64,
        reclaimed: reclaimed as i64,
        ..Default::default()
    };
    for event in claimed {
        let Some(path) = outbox_repo::webhook_path(&event.r#type) else {
            // An event type this build cannot route is a bug, not a transient failure: dead-letter
            // it so an operator sees it instead of a hot retry loop.
            let error = format!("unknown event type {}", event.r#type);
            dead_letter(pool, &event, error).await?;
            summary.failed += 1;
            continue;
        };
        let url = values
            .get(&format!("webhook_{path}"))
            .cloned()
            .unwrap_or_default();
        if url.is_empty() {
            let error = format!("webhook_{path} is not configured");
            dead_letter(pool, &event, error).await?;
            summary.failed += 1;
            continue;
        }

        let payload: Value = serde_json::from_str(&event.payload).unwrap_or_else(|_| json!({}));
        let body = canonical_json(&payload);
        let signature = sign_body(&secret, &body);
        let attempt = event.attempts + 1;

        let response = http
            .post(&url)
            .timeout(timeout)
            .header("Content-Type", "application/json; charset=utf-8")
            .header("X-Webhook-Signature", signature)
            .header("X-Event-Id", &event.id)
            .header(
                "X-Webhook-Timestamp",
                chrono::Utc::now().timestamp().to_string(),
            )
            .header("X-Event-Type", &event.r#type)
            .header("User-Agent", "Kuytu-Outbox/1")
            .body(body)
            .send()
            .await;

        match response {
            Ok(response) if response.status().is_success() => {
                if !outbox_repo::mark_delivered(pool, &event.id)
                    .await
                    .map_err(ApiError::internal)?
                {
                    // The lease expired and another dispatcher took the row: our result is stale and
                    // must not be reported as a delivery (ADR-121).
                    tracing::warn!(
                        event_id = %event.id,
                        "delivery finished after the claim was reclaimed; result discarded"
                    );
                    continue;
                }
                summary.delivered += 1;
            }
            Ok(response) => {
                // The status alone says nothing about *why*: a 500 from `Verify signature` (a secret
                // mismatch) and a 500 from the review call look identical in the console. n8n
                // answers a JSON error body, so keep its first 300 characters.
                let status = response.status().as_u16();
                let body = response.text().await.unwrap_or_default();
                let detail: String = body.chars().take(300).collect();
                let error = if detail.trim().is_empty() {
                    format!("HTTP {status}")
                } else {
                    format!("HTTP {status}: {detail}")
                };
                record_failure(pool, &event, attempt, error, max_attempts).await?;
                summary.failed += 1;
            }
            Err(error) => {
                // A timeout means the workflow took longer than the budget (n8n answered `200`
                // only after the review call); any other error is a transport failure. Naming the
                // two apart is what turns "failed" into an actionable line.
                let text = if error.is_timeout() {
                    format!("timeout after {}s", timeout.as_secs())
                } else {
                    error.to_string()
                };
                let text: String = text.chars().take(1000).collect();
                record_failure(pool, &event, attempt, text, max_attempts).await?;
                summary.failed += 1;
            }
        }
    }
    Ok(summary)
}

/// Schedule a retry, or dead-letter once the attempt budget is spent.
async fn record_failure(
    pool: &MySqlPool,
    event: &outbox_repo::ClaimedEvent,
    attempt: i64,
    error: String,
    max_attempts: i64,
) -> Result<(), ApiError> {
    if attempt >= max_attempts {
        return dead_letter(pool, event, error).await;
    }
    let next = chrono::Utc::now().naive_utc() + backoff_delay(attempt);
    if !outbox_repo::mark_failed(pool, &event.id, next, &error)
        .await
        .map_err(ApiError::internal)?
    {
        tracing::warn!(
            event_id = %event.id,
            "failure arrived after the claim was reclaimed; result discarded"
        );
        return Ok(());
    }
    tracing::warn!(
        event_id = %event.id,
        attempt,
        %error,
        "outbox delivery failed, retrying"
    );
    Ok(())
}

/// Dead-letter one event and leave an audit trail an operator can act on.
///
/// `audit_log.target_id` is a `BIGINT`, so the UUID lives in `details.event_id` instead.
async fn dead_letter(
    pool: &MySqlPool,
    event: &outbox_repo::ClaimedEvent,
    error: String,
) -> Result<(), ApiError> {
    // The dead-letter is conditional on the mark: an audit row for a delivery this dispatcher no
    // longer owns is exactly the duplicate ADR-121 removed, just in a different table.
    if !outbox_repo::mark_dead(pool, &event.id, &error)
        .await
        .map_err(ApiError::internal)?
    {
        tracing::warn!(
            event_id = %event.id,
            "dead-letter arrived after the claim was reclaimed; nothing recorded"
        );
        return Ok(());
    }
    crate::repo::audit::create_actor(
        pool,
        None,
        None,
        "outbox_dead",
        "outbound_event",
        0,
        &json!({
            "automated": true,
            "actor": "system",
            "event_id": event.id,
            "type": event.r#type,
            "attempts": event.attempts + 1,
            "last_error": error,
        }),
    )
    .await
    .map_err(ApiError::internal)?;
    tracing::warn!(event_id = %event.id, %error, "outbox event dead-lettered");
    Ok(())
}

/// Drop delivered events older than `days` (dead ones stay for the incident trail).
pub async fn prune(pool: &MySqlPool, days: i64) -> Result<u64, ApiError> {
    let cutoff = chrono::Utc::now().naive_utc() - chrono::Duration::days(days.max(1));
    outbox_repo::prune_delivered(pool, cutoff)
        .await
        .map_err(ApiError::internal)
}

/// Read one integration value as an integer, falling back to the documented default.
fn value_int(values: &std::collections::HashMap<String, String>, key: &str, default: i64) -> i64 {
    values
        .get(key)
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_matches_the_python_helper() {
        // Known answer computed with `hmac.new(b"secret", body, sha256)`: the receiver recomputes
        // exactly this, so a format change here breaks every n8n workflow.
        assert_eq!(
            sign_body("secret", br#"{"a":1}"#),
            "sha256=aa9e2e3575f5d7098b6caccd790888c36d5fdb63342a73bada2d6a51747a8494"
        );
    }

    #[test]
    fn canonical_json_sorts_every_level() {
        let value =
            serde_json::from_str::<Value>(r#"{"z":1,"a":{"y":2,"b":[{"d":4,"c":3}]}}"#).unwrap();
        assert_eq!(
            String::from_utf8(canonical_json(&value)).unwrap(),
            r#"{"a":{"b":[{"c":3,"d":4}],"y":2},"z":1}"#
        );
    }

    #[test]
    fn backoff_grows_then_caps() {
        let first = backoff_delay(1).num_seconds();
        let second = backoff_delay(2).num_seconds();
        assert!((30..=39).contains(&first), "first retry was {first}s");
        assert!(second > first, "backoff must grow: {second} <= {first}");
        assert!(
            backoff_delay(50).num_seconds() <= BACKOFF_CAP_SECONDS * 2,
            "backoff must stay capped"
        );
    }
}
