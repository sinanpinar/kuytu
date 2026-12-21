//! AI generation rows: the job table, the price matrix and the settings row.

use sqlx::{MySql, MySqlPool, QueryBuilder};

use crate::model::ai_generation::{JobRow, PriceRow, SettingsRow};

/// One job by id.
pub async fn job(pool: &MySqlPool, id: &str) -> sqlx::Result<Option<JobRow>> {
    let sql = format!("SELECT {} FROM ai_story_jobs WHERE id = ?", JobRow::COLUMNS);
    sqlx::query_as::<_, JobRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// One job by id, locked for the rest of the transaction (the callback paths).
pub async fn job_for_update(pool: &MySqlPool, id: &str) -> sqlx::Result<Option<JobRow>> {
    let sql = format!(
        "SELECT {} FROM ai_story_jobs WHERE id = ? FOR UPDATE",
        JobRow::COLUMNS
    );
    sqlx::query_as::<_, JobRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// One job by its idempotency key.
pub async fn job_by_key(pool: &MySqlPool, key: &str) -> sqlx::Result<Option<JobRow>> {
    let sql = format!(
        "SELECT {} FROM ai_story_jobs WHERE idempotency_key = ?",
        JobRow::COLUMNS
    );
    sqlx::query_as::<_, JobRow>(sqlx::AssertSqlSafe(sql))
        .bind(key)
        .fetch_optional(pool)
        .await
}

/// A user's jobs, newest first.
pub async fn jobs_for_user(pool: &MySqlPool, user_id: i64) -> sqlx::Result<Vec<JobRow>> {
    let sql = format!(
        "SELECT {} FROM ai_story_jobs WHERE user_id = ? ORDER BY created_at DESC, id DESC",
        JobRow::COLUMNS
    );
    sqlx::query_as::<_, JobRow>(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .fetch_all(pool)
        .await
}

/// Every job, optionally filtered by status, one page at a time (the admin list).
///
/// It used to return the whole table — no `skip`, no `limit`, no count — which breaks the shared
/// pagination rule and leaves an operator unable to reach a second page (ADR-120).
pub async fn all_jobs(
    pool: &MySqlPool,
    status: Option<&str>,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<JobRow>> {
    let mut builder: QueryBuilder<MySql> =
        QueryBuilder::new(format!("SELECT {} FROM ai_story_jobs", JobRow::COLUMNS));
    push_job_filters(&mut builder, status);
    builder.push(" ORDER BY created_at DESC, id DESC LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<JobRow>().fetch_all(pool).await
}

/// How many jobs the same filter matches — the admin console's "of N" (ADR-120).
pub async fn jobs_total(pool: &MySqlPool, status: Option<&str>) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("SELECT COUNT(*) FROM ai_story_jobs");
    push_job_filters(&mut builder, status);
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// The shared `WHERE` clause for both statements above.
fn push_job_filters(builder: &mut QueryBuilder<MySql>, status: Option<&str>) {
    if let Some(status) = status {
        builder.push(" WHERE status = ");
        builder.push_bind(status.to_owned());
    }
}

/// How many jobs the user has in an active status.
pub async fn count_active(pool: &MySqlPool, user_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM ai_story_jobs WHERE user_id = ? \
         AND status IN ('queued', 'running', 'awaiting_top_up')",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
}

/// How many jobs the user created since a moment (the daily limit).
pub async fn count_created_since(
    pool: &MySqlPool,
    user_id: i64,
    since: chrono::NaiveDateTime,
) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM ai_story_jobs WHERE user_id = ? AND created_at >= ?")
        .bind(user_id)
        .bind(since)
        .fetch_one(pool)
        .await
}

/// Insert a new job.
#[allow(clippy::too_many_arguments)]
pub async fn create_job(
    pool: &MySqlPool,
    id: &str,
    user_id: i64,
    brief: &serde_json::Value,
    chapter_count: i64,
    words_per_chapter: i64,
    price_snapshot: &serde_json::Value,
    coin_cost: i64,
    idempotency_key: &str,
    is_test: bool,
) -> sqlx::Result<JobRow> {
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO ai_story_jobs (id, user_id, attempt, status, brief, chapter_count, \
         words_per_chapter, generated_chapters, price_snapshot, coin_cost, refund_coins, \
         idempotency_key, is_test, progress, created_at) \
         VALUES (?, ?, 0, 'queued', ?, ?, ?, 0, ?, ?, 0, ?, ?, 0, ?)",
    )
    .bind(id)
    .bind(user_id)
    .bind(serde_json::to_string(brief).unwrap_or_else(|_| "{}".to_owned()))
    .bind(chapter_count)
    .bind(words_per_chapter)
    .bind(serde_json::to_string(price_snapshot).unwrap_or_else(|_| "{}".to_owned()))
    .bind(coin_cost)
    .bind(idempotency_key)
    .bind(is_test)
    .bind(now)
    .execute(pool)
    .await?;
    job(pool, id).await?.ok_or(sqlx::Error::RowNotFound)
}

/// The mutable columns of a job. `None` leaves a column alone.
#[derive(Debug, Default)]
pub struct JobChanges {
    pub status: Option<String>,
    pub attempt: Option<i64>,
    pub generated_chapters: Option<i64>,
    pub last_result_attempt: Option<Option<i64>>,
    pub progress: Option<i64>,
    pub refund_coins: Option<i64>,
    pub story_id: Option<Option<i64>>,
    pub workflow_execution_id: Option<Option<String>>,
    pub error_detail: Option<Option<String>>,
    pub started_at: Option<Option<chrono::NaiveDateTime>>,
    pub completed_at: Option<Option<chrono::NaiveDateTime>>,
}

/// Apply a change set to one job.
pub async fn update_job(
    pool: &MySqlPool,
    id: &str,
    changes: &JobChanges,
) -> sqlx::Result<Option<JobRow>> {
    let mut builder: sqlx::QueryBuilder<sqlx::MySql> =
        sqlx::QueryBuilder::new("UPDATE ai_story_jobs SET ");
    {
        let mut separated = builder.separated(", ");
        macro_rules! set {
            ($field:expr, $column:literal) => {
                if let Some(value) = &$field {
                    separated.push(concat!($column, " = "));
                    separated.push_bind_unseparated(value.clone());
                }
            };
        }
        set!(changes.status, "status");
        set!(changes.attempt, "attempt");
        set!(changes.generated_chapters, "generated_chapters");
        set!(changes.last_result_attempt, "last_result_attempt");
        set!(changes.progress, "progress");
        set!(changes.refund_coins, "refund_coins");
        set!(changes.story_id, "story_id");
        set!(changes.workflow_execution_id, "workflow_execution_id");
        set!(changes.error_detail, "error_detail");
        set!(changes.started_at, "started_at");
        set!(changes.completed_at, "completed_at");
    }
    builder.push(" WHERE id = ");
    builder.push_bind(id.to_owned());
    builder.build().execute(pool).await?;
    job(pool, id).await
}

/// The whole price matrix, cheapest tier first.
pub async fn prices(pool: &MySqlPool) -> sqlx::Result<Vec<PriceRow>> {
    sqlx::query_as::<_, PriceRow>(
        "SELECT id, word_count, coins_per_chapter, is_active, updated_at \
         FROM ai_story_generation_prices ORDER BY word_count ASC",
    )
    .fetch_all(pool)
    .await
}

/// One price tier by its word count.
pub async fn price_for_words(pool: &MySqlPool, word_count: i64) -> sqlx::Result<Option<PriceRow>> {
    sqlx::query_as::<_, PriceRow>(
        "SELECT id, word_count, coins_per_chapter, is_active, updated_at \
         FROM ai_story_generation_prices WHERE word_count = ?",
    )
    .bind(word_count)
    .fetch_optional(pool)
    .await
}

/// Upsert one price tier (the matrix is admin-editable).
pub async fn upsert_price(
    pool: &MySqlPool,
    word_count: i64,
    coins_per_chapter: i64,
    is_active: bool,
    actor_id: i64,
) -> sqlx::Result<()> {
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO ai_story_generation_prices (word_count, coins_per_chapter, is_active, \
         updated_by_id, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE coins_per_chapter = VALUES(coins_per_chapter), \
         is_active = VALUES(is_active), updated_by_id = VALUES(updated_by_id), \
         updated_at = VALUES(updated_at)",
    )
    .bind(word_count)
    .bind(coins_per_chapter)
    .bind(is_active)
    .bind(actor_id)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await
    .map(|_| ())
}

/// The single settings row; the row is seeded by the migration, so a miss is a real failure.
pub async fn settings(pool: &MySqlPool) -> sqlx::Result<SettingsRow> {
    sqlx::query_as::<_, SettingsRow>(
        "SELECT enabled, test_mode, min_chapters, max_chapters, default_chapters, \
         max_categories, max_tags, max_active_jobs_per_user, daily_job_limit, \
         max_top_up_attempts, job_timeout_minutes, test_max_chars_per_chapter, auto_submit \
         FROM ai_generation_settings WHERE id = 1",
    )
    .fetch_one(pool)
    .await
}

/// Write every settings column (the PATCH path passes the merged row).
pub async fn save_settings(pool: &MySqlPool, row: &SettingsRow, actor_id: i64) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE ai_generation_settings SET enabled = ?, test_mode = ?, min_chapters = ?, \
         max_chapters = ?, default_chapters = ?, max_categories = ?, max_tags = ?, \
         max_active_jobs_per_user = ?, daily_job_limit = ?, max_top_up_attempts = ?, \
         job_timeout_minutes = ?, test_max_chars_per_chapter = ?, auto_submit = ?, \
         updated_by_id = ?, updated_at = ? WHERE id = 1",
    )
    .bind(row.enabled)
    .bind(row.test_mode)
    .bind(row.min_chapters)
    .bind(row.max_chapters)
    .bind(row.default_chapters)
    .bind(row.max_categories)
    .bind(row.max_tags)
    .bind(row.max_active_jobs_per_user)
    .bind(row.daily_job_limit)
    .bind(row.max_top_up_attempts)
    .bind(row.job_timeout_minutes)
    .bind(row.test_max_chars_per_chapter)
    .bind(row.auto_submit)
    .bind(actor_id)
    .bind(chrono::Utc::now().naive_utc())
    .execute(pool)
    .await
    .map(|_| ())
}

/// Jobs still running past their deadline (the timeout sweep).
pub async fn timed_out_jobs(
    pool: &MySqlPool,
    cutoff: chrono::NaiveDateTime,
) -> sqlx::Result<Vec<JobRow>> {
    let sql = format!(
        "SELECT {} FROM ai_story_jobs \
         WHERE status IN ('queued', 'running', 'awaiting_top_up') AND created_at <= ? \
         ORDER BY created_at ASC, id ASC",
        JobRow::COLUMNS
    );
    sqlx::query_as::<_, JobRow>(sqlx::AssertSqlSafe(sql))
        .bind(cutoff)
        .fetch_all(pool)
        .await
}
