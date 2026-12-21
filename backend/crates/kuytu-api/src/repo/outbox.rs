//! The transactional outbox: one row per event the automation layer must be told about.
//!
//! The insert happens inside the caller's transaction, so a rolled-back request emits nothing and a
//! committed one is never lost. Delivery (claim → sign → retry → dead) belongs to the worker and
//! arrives with W9; this module only queues.

use serde_json::Value;
use sqlx::{MySql, MySqlPool, QueryBuilder};

/// How long a claim is held before another dispatcher may take the row back (ADR-121).
///
/// A delivery is bounded by the integration's `delivery_timeout_seconds` (capped at 120), so five
/// minutes is comfortably longer than any single attempt and short enough that a crashed dispatcher
/// does not strand an event for long.
pub const CLAIM_LEASE_SECONDS: i64 = 300;

/// Every status a row can hold, in lifecycle order. `ck_outbox_status` enforces the same set, and
/// the console's filter and the router's validation both read this one list (ADR-121).
pub const STATUSES: [&str; 5] = ["pending", "processing", "delivered", "failed", "dead"];

/// The event types the application emits. The string is the wire name and must not drift.
pub const STORY_SUBMITTED: &str = "story.submitted";
/// See [`STORY_SUBMITTED`].
pub const CHAPTER_SUBMITTED: &str = "chapter.submitted";

/// Queue one event and return its id.
///
/// `payload` is the whole envelope (`event_id`, `event_type`, `version`, `occurred_at`, `data`):
/// the signature covers these exact bytes, so the envelope is built here rather than at delivery.
pub async fn enqueue(
    pool: &MySqlPool,
    event_type: &str,
    data: &Value,
    dedupe_key: Option<&str>,
) -> sqlx::Result<String> {
    let event_id = uuid::Uuid::new_v4().to_string();
    let envelope = serde_json::json!({
        "event_id": event_id,
        "event_type": event_type,
        "version": 1,
        "occurred_at": chrono::Utc::now()
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string(),
        "data": data,
    });
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO outbound_events (id, type, payload, status, attempts, next_attempt_at, \
         dedupe_key, created_at) VALUES (?, ?, ?, 'pending', 0, ?, ?, ?)",
    )
    .bind(&event_id)
    .bind(event_type)
    .bind(serde_json::to_string(&envelope).unwrap_or_else(|_| "{}".to_owned()))
    .bind(now)
    .bind(dedupe_key)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(event_id)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_wire_names_are_the_documented_ones() {
        // The n8n workflows switch on these strings; a rename is a breaking change.
        assert_eq!(super::STORY_SUBMITTED, "story.submitted");
        assert_eq!(super::CHAPTER_SUBMITTED, "chapter.submitted");
    }
}

// ── Delivery (the worker's half) ───────────────────────────────────────────

/// The event types the automation layer can deliver.
///
/// `story.submitted` and `chapter.submitted` were the first two (W4b); the report and generation
/// events arrive with W7/W8. The list is the wire vocabulary and must not drift.
pub const REPORT_CREATED: &str = "report.created";
/// See [`REPORT_CREATED`].
pub const USER_REPORT_THRESHOLD: &str = "user.report_threshold";
/// See [`REPORT_CREATED`].
pub const STORY_GENERATION_REQUESTED: &str = "story.generation_requested";

/// The webhook path a delivery event type posts to (the n8n integration's own naming).
pub fn webhook_path(event_type: &str) -> Option<&'static str> {
    match event_type {
        STORY_SUBMITTED => Some("story_submitted"),
        CHAPTER_SUBMITTED => Some("chapter_submitted"),
        REPORT_CREATED => Some("report_created"),
        USER_REPORT_THRESHOLD => Some("user_report_threshold"),
        STORY_GENERATION_REQUESTED => Some("story_generation_requested"),
        _ => None,
    }
}

/// Every event type this build emits, in the order an operator sees them.
///
/// The console lists these instead of the database's distinct `type` values: an event type nobody
/// emits any more would otherwise linger in a filter dropdown for ever, and a type that exists but
/// has never fired must still be selectable. Keep in step with [`webhook_path`] — the unit test
/// below holds them together.
pub const EVENT_TYPES: [&str; 5] = [
    STORY_SUBMITTED,
    CHAPTER_SUBMITTED,
    REPORT_CREATED,
    USER_REPORT_THRESHOLD,
    STORY_GENERATION_REQUESTED,
];

#[cfg(test)]
mod vocabulary_tests {
    #[test]
    fn every_listed_event_type_routes_to_a_webhook_path() {
        for event_type in super::EVENT_TYPES {
            assert!(
                super::webhook_path(event_type).is_some(),
                "{event_type} has no webhook path",
            );
        }
    }
}

/// One claimed event, ready to be signed and sent.
#[derive(Debug, Clone)]
pub struct ClaimedEvent {
    pub id: String,
    pub r#type: String,
    pub attempts: i64,
    /// The envelope exactly as it was queued, which is what the signature must cover.
    pub payload: String,
}

/// Claim up to `limit` due events, and **hold** them.
///
/// Two statements in one transaction: select the due rows with `FOR UPDATE SKIP LOCKED`, then move
/// them to `processing` with the lease deadline in `next_attempt_at`. The `UPDATE` is what makes the
/// claim real — selecting alone left the rows `pending`, so a second dispatcher read the same ones
/// and delivered them too (ADR-121, measured at two deliveries per event).
///
/// The lease also gives a crashed dispatcher a way back: [`reclaim_expired`] moves a row whose
/// deadline passed to `failed`, where the normal backoff picks it up.
pub async fn claim_due(pool: &MySqlPool, limit: u32) -> sqlx::Result<Vec<ClaimedEvent>> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query_as::<_, (String, String, i64, String)>(
        "SELECT id, type, attempts, CAST(payload AS CHAR) AS payload FROM outbound_events \
         WHERE status IN ('pending', 'failed') AND next_attempt_at <= NOW() \
         ORDER BY next_attempt_at ASC, id ASC LIMIT ? FOR UPDATE SKIP LOCKED",
    )
    .bind(limit)
    .fetch_all(&mut *tx)
    .await?;
    if rows.is_empty() {
        tx.commit().await?;
        return Ok(Vec::new());
    }

    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "UPDATE outbound_events SET status = 'processing', next_attempt_at = \
         DATE_ADD(NOW(), INTERVAL ",
    );
    builder.push_bind(CLAIM_LEASE_SECONDS);
    builder.push(" SECOND) WHERE status IN ('pending', 'failed') AND id IN (");
    let mut separated = builder.separated(", ");
    for (id, _, _, _) in &rows {
        separated.push_bind(id.clone());
    }
    separated.push_unseparated(")");
    let claimed = builder.build().execute(&mut *tx).await?.rows_affected();

    if claimed as usize != rows.len() {
        // The rows were locked by the select above, so this cannot happen — and if it ever does, a
        // half-claimed batch is worse than a retry.
        return Err(sqlx::Error::Protocol(format!(
            "claimed {claimed} of {} due events",
            rows.len()
        )));
    }
    tx.commit().await?;

    Ok(rows
        .into_iter()
        .map(|(id, r#type, attempts, payload)| ClaimedEvent {
            id,
            r#type,
            attempts,
            payload,
        })
        .collect())
}

/// Return a row whose lease expired to the queue as a failed attempt.
///
/// A dispatcher that dies mid-delivery leaves its row in `processing` for ever: nothing selects it
/// and nothing writes it. The lease deadline lives in `next_attempt_at`, so this is one statement.
pub async fn reclaim_expired(pool: &MySqlPool) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "UPDATE outbound_events SET status = 'failed', \
         last_error = 'claim expired before delivery finished', next_attempt_at = NOW() \
         WHERE status = 'processing' AND next_attempt_at <= NOW()",
    )
    .execute(pool)
    .await?
    .rows_affected())
}

/// Mark one event delivered; the attempt counter still moves, so the history is complete.
///
/// `AND status = 'processing'`: only the dispatcher that still holds the claim may finish it. A
/// stale one (its lease was reclaimed) writes nothing and learns it by the returned `false`.
pub async fn mark_delivered(pool: &MySqlPool, id: &str) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "UPDATE outbound_events SET status = 'delivered', delivered_at = ?, last_error = NULL, \
         attempts = attempts + 1 WHERE id = ? AND status = 'processing'",
    )
    .bind(chrono::Utc::now().naive_utc())
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected()
        == 1)
}

/// Schedule the next attempt after a failure. Only the claim holder may write it.
pub async fn mark_failed(
    pool: &MySqlPool,
    id: &str,
    next_attempt_at: chrono::NaiveDateTime,
    error: &str,
) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "UPDATE outbound_events SET status = 'failed', next_attempt_at = ?, last_error = ?, \
         attempts = attempts + 1 WHERE id = ? AND status = 'processing'",
    )
    .bind(next_attempt_at)
    .bind(error.chars().take(1000).collect::<String>())
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected()
        == 1)
}

/// Give up on an event: the attempt budget is spent and an operator must look at it.
pub async fn mark_dead(pool: &MySqlPool, id: &str, error: &str) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "UPDATE outbound_events SET status = 'dead', last_error = ?, attempts = attempts + 1 \
         WHERE id = ? AND status = 'processing'",
    )
    .bind(error.chars().take(1000).collect::<String>())
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected()
        == 1)
}

/// Delete delivered events older than `before`; dead ones stay for the incident trail.
pub async fn prune_delivered(pool: &MySqlPool, before: chrono::NaiveDateTime) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("DELETE FROM outbound_events WHERE status = 'delivered' AND delivered_at < ?")
            .bind(before)
            .execute(pool)
            .await?
            .rows_affected(),
    )
}

/// How many events are still queued or in flight (lets the worker skip a pointless query).
///
/// `processing` counts: a row a dispatcher holds is not delivered yet, and reporting only `pending`
/// made an in-flight backlog look empty.
pub async fn pending_count(pool: &MySqlPool) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM outbound_events WHERE status IN ('pending', 'failed', 'processing')",
    )
    .fetch_one(pool)
    .await
}
