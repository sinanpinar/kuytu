//! Automation reads and writes: the mode row, the outbox console and the agreement counters.
//!
//! The mode lives in `settings` under `AUTOMATION_MODE`, and it is **not** a registry entry: the
//! admin settings panel owns its documented keys, and turning automation off is a safety action, so
//! the automation console owns this one row instead (`memory-bank/reference/automation.md`).

use sqlx::{MySql, MySqlPool, QueryBuilder};

/// The setting key holding the mode.
pub const MODE_KEY: &str = "AUTOMATION_MODE";

/// The stored mode row: value plus when it was last written.
pub async fn mode_row(pool: &MySqlPool) -> sqlx::Result<Option<(String, chrono::NaiveDateTime)>> {
    sqlx::query_as(
        "SELECT value, updated_at FROM settings \
         WHERE service = 'app' AND setting_key = 'AUTOMATION_MODE'",
    )
    .fetch_optional(pool)
    .await
}

/// Write the mode row and return nothing; the caller audits.
pub async fn set_mode(pool: &MySqlPool, mode: &str, actor_id: i64) -> sqlx::Result<()> {
    crate::repo::settings::upsert_app_setting(pool, MODE_KEY, mode, actor_id).await
}

/// `{status: count}` over every outbox row.
pub async fn outbox_status_counts(pool: &MySqlPool) -> sqlx::Result<Vec<(String, i64)>> {
    sqlx::query_as("SELECT status, COUNT(*) FROM outbound_events GROUP BY status")
        .fetch_all(pool)
        .await
}

/// How many rows the same filters match — the list's `X-Total-Count`.
///
/// Without it a filtered list cannot say "1–50 of 214", and an operator reading a page of failures
/// has no way to tell a single stuck event from a backlog.
pub async fn outbox_count(pool: &MySqlPool, filters: &OutboxFilters) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> =
        QueryBuilder::new("SELECT COUNT(*) FROM outbound_events WHERE 1 = 1");
    push_filters(&mut builder, filters);
    builder.build_query_scalar().fetch_one(pool).await
}

/// How many events were dead-lettered after `since`.
///
/// A `dead` total is cumulative and never falls, so a single incident leaves the health panel red
/// for ever. The console shows the window instead; the total stays available as a second number.
pub async fn dead_since(pool: &MySqlPool, since: chrono::NaiveDateTime) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM outbound_events \
         WHERE status = 'dead' AND next_attempt_at >= ?",
    )
    .bind(since)
    .fetch_one(pool)
    .await
}

/// The four filters, shared by the list and its count so the two can never disagree.
fn push_filters(builder: &mut QueryBuilder<MySql>, filters: &OutboxFilters) {
    if let Some(status) = filters.status.as_deref() {
        builder.push(" AND status = ");
        builder.push_bind(status.to_owned());
    }
    if let Some(event_type) = filters.event_type.as_deref() {
        builder.push(" AND type = ");
        builder.push_bind(event_type.to_owned());
    }
    if let Some(since) = filters.since {
        builder.push(" AND created_at >= ");
        builder.push_bind(since);
    }
    if let Some(until) = filters.until {
        builder.push(" AND created_at <= ");
        builder.push_bind(until);
    }
}

/// How many events were delivered after `since`.
pub async fn delivered_since(pool: &MySqlPool, since: chrono::NaiveDateTime) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM outbound_events WHERE status = 'delivered' AND delivered_at >= ?",
    )
    .bind(since)
    .fetch_one(pool)
    .await
}

/// The oldest still-undelivered event's timestamp, if any.
///
/// `failed` and `processing` count: an event waiting on its backoff or held by a dispatcher is not
/// delivered either, and reporting only `pending` made a ten-minute backlog read as an empty queue.
pub async fn oldest_pending_at(pool: &MySqlPool) -> sqlx::Result<Option<chrono::NaiveDateTime>> {
    sqlx::query_scalar(
        "SELECT MIN(created_at) FROM outbound_events \
         WHERE status IN ('pending', 'failed', 'processing')",
    )
    .fetch_one(pool)
    .await
}

/// One outbox row as the admin table shows it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OutboxRow {
    pub id: String,
    pub r#type: String,
    pub status: String,
    pub attempts: i64,
    pub next_attempt_at: chrono::NaiveDateTime,
    pub last_error: Option<String>,
    pub created_at: chrono::NaiveDateTime,
    pub delivered_at: Option<chrono::NaiveDateTime>,
    pub payload: String,
}

/// The outbox list filters.
#[derive(Debug, Default, Clone)]
pub struct OutboxFilters {
    pub status: Option<String>,
    pub event_type: Option<String>,
    pub since: Option<chrono::NaiveDateTime>,
    pub until: Option<chrono::NaiveDateTime>,
}

/// One page of the outbox, newest first.
pub async fn outbox_events(
    pool: &MySqlPool,
    filters: &OutboxFilters,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<OutboxRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "SELECT id, type, status, attempts, next_attempt_at, last_error, created_at, \
         delivered_at, CAST(payload AS CHAR) AS payload \
         FROM outbound_events WHERE 1 = 1",
    );
    push_filters(&mut builder, filters);
    builder.push(" ORDER BY created_at DESC, id DESC LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<OutboxRow>().fetch_all(pool).await
}

/// One outbox row by id.
pub async fn outbox_event(pool: &MySqlPool, id: &str) -> sqlx::Result<Option<OutboxRow>> {
    sqlx::query_as::<_, OutboxRow>(
        "SELECT id, type, status, attempts, next_attempt_at, last_error, created_at, \
         delivered_at, CAST(payload AS CHAR) AS payload FROM outbound_events WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Put a failed, dead or stuck-processing event back in the queue.
///
/// Returns `None` when the id is unknown, so the caller answers 404; a delivered event is left
/// alone because redelivering it would emit a second copy of a business fact. `processing` is
/// accepted because a dispatcher that died mid-delivery leaves a row nothing else can move — the
/// operator's requeue is the manual half of the reaper (ADR-121).
pub async fn requeue(pool: &MySqlPool, id: &str) -> sqlx::Result<Option<OutboxRow>> {
    let now = chrono::Utc::now().naive_utc();
    let affected = sqlx::query(
        "UPDATE outbound_events SET status = 'pending', attempts = 0, next_attempt_at = ?, \
         last_error = NULL, delivered_at = NULL \
         WHERE id = ? AND status IN ('failed', 'dead', 'processing')",
    )
    .bind(now)
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected();
    if affected == 0 {
        return Ok(None);
    }
    outbox_event(pool, id).await
}

/// `(compared, agreed)` over the cases inside the agreement window.
pub async fn agreement_counts(
    pool: &MySqlPool,
    since: chrono::NaiveDateTime,
) -> sqlx::Result<(i64, i64)> {
    let row: (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), CAST(COALESCE(SUM(ai_human_agreed), 0) AS SIGNED) \
         FROM moderation_cases WHERE ai_human_agreed IS NOT NULL AND updated_at >= ?",
    )
    .bind(since)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// One recent automated decision, for the automation console.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct DecisionRow {
    pub id: i64,
    pub target_type: String,
    pub target_id: i64,
    pub decision: String,
    pub confidence: Option<String>,
    pub priority: String,
    pub created_at: chrono::NaiveDateTime,
}

/// The latest automated decisions, newest first.
pub async fn recent_decisions(pool: &MySqlPool, limit: u64) -> sqlx::Result<Vec<DecisionRow>> {
    sqlx::query_as::<_, DecisionRow>(
        "SELECT id, target_type, target_id, decision, CAST(confidence AS CHAR) AS confidence, \
         priority, created_at FROM moderation_reviews WHERE automated = 1 \
         ORDER BY created_at DESC, id DESC LIMIT ?",
    )
    .bind(limit)
    .fetch_all(pool)
    .await
}
