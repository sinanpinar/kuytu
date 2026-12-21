//! Paid AI story generation: jobs, the price matrix and the runtime settings.

use chrono::NaiveDateTime;
use sqlx::FromRow;

/// One generation job.
#[derive(Debug, Clone, FromRow)]
pub struct JobRow {
    pub id: String,
    pub user_id: i64,
    pub attempt: i64,
    pub status: String,
    /// `brief` JSON, cast to text at the select.
    pub brief: String,
    pub chapter_count: i64,
    pub words_per_chapter: i64,
    pub generated_chapters: i64,
    pub last_result_attempt: Option<i64>,
    /// `price_snapshot` JSON, cast to text at the select.
    pub price_snapshot: String,
    pub coin_cost: i64,
    pub refund_coins: i64,
    pub story_id: Option<i64>,
    pub workflow_execution_id: Option<String>,
    pub progress: i64,
    pub error_detail: Option<String>,
    pub idempotency_key: String,
    pub is_test: bool,
    pub created_at: NaiveDateTime,
    pub started_at: Option<NaiveDateTime>,
    pub completed_at: Option<NaiveDateTime>,
}

impl JobRow {
    /// The `SELECT` list; every JSON column is cast because sqlx does not decode MySQL JSON.
    pub const COLUMNS: &'static str = "id, user_id, attempt, status, CAST(brief AS CHAR) AS brief, \
        chapter_count, words_per_chapter, generated_chapters, last_result_attempt, \
        CAST(price_snapshot AS CHAR) AS price_snapshot, coin_cost, refund_coins, story_id, \
        workflow_execution_id, progress, error_detail, idempotency_key, is_test, created_at, \
        started_at, completed_at";

    /// The brief as a JSON object.
    pub fn brief_json(&self) -> serde_json::Value {
        serde_json::from_str(&self.brief).unwrap_or_else(|_| serde_json::json!({}))
    }

    /// The price snapshot as a JSON object.
    pub fn price_json(&self) -> serde_json::Value {
        serde_json::from_str(&self.price_snapshot).unwrap_or_else(|_| serde_json::json!({}))
    }
}

/// One row of the admin-editable price matrix.
#[derive(Debug, Clone, FromRow)]
pub struct PriceRow {
    pub id: i64,
    pub word_count: i64,
    pub coins_per_chapter: i64,
    pub is_active: bool,
    pub updated_at: Option<NaiveDateTime>,
}

/// The single runtime settings row.
#[derive(Debug, Clone, FromRow)]
pub struct SettingsRow {
    pub enabled: bool,
    pub test_mode: bool,
    pub min_chapters: i64,
    pub max_chapters: i64,
    pub default_chapters: i64,
    pub max_categories: i64,
    pub max_tags: i64,
    pub max_active_jobs_per_user: i64,
    pub daily_job_limit: i64,
    pub max_top_up_attempts: i64,
    pub job_timeout_minutes: i64,
    pub test_max_chars_per_chapter: i64,
    pub auto_submit: bool,
}

/// The job lifecycle values (`ck_ai_jobs_status`).
pub const JOB_QUEUED: &str = "queued";
/// See [`JOB_QUEUED`].
pub const JOB_RUNNING: &str = "running";
/// See [`JOB_QUEUED`].
pub const JOB_AWAITING_TOP_UP: &str = "awaiting_top_up";
/// See [`JOB_QUEUED`].
pub const JOB_COMPLETED: &str = "completed";
/// See [`JOB_QUEUED`].
pub const JOB_PARTIALLY_COMPLETED: &str = "partially_completed";
/// See [`JOB_QUEUED`].
pub const JOB_FAILED: &str = "failed";
/// See [`JOB_QUEUED`].
pub const JOB_CANCELLED: &str = "cancelled";
/// See [`JOB_QUEUED`].
pub const JOB_EXPIRED: &str = "expired";
