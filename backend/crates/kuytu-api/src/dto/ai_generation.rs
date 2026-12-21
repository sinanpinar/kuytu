//! Wire shapes for paid AI story generation.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use crate::model::ai_generation::{JobRow, PriceRow, SettingsRow};

/// One price tier.
#[derive(Debug, Serialize, ToSchema)]
pub struct AiPriceDto {
    pub id: i64,
    pub word_count: i64,
    pub coins_per_chapter: i64,
    pub is_active: bool,
    pub updated_at: Option<String>,
}

impl AiPriceDto {
    pub fn from_row(row: &PriceRow) -> Self {
        Self {
            id: row.id,
            word_count: row.word_count,
            coins_per_chapter: row.coins_per_chapter,
            is_active: row.is_active,
            updated_at: row.updated_at.map(|value| value.to_string()),
        }
    }
}

/// The runtime settings.
#[derive(Debug, Serialize, ToSchema)]
pub struct AiSettingsDto {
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

impl From<&SettingsRow> for AiSettingsDto {
    fn from(row: &SettingsRow) -> Self {
        Self {
            enabled: row.enabled,
            test_mode: row.test_mode,
            min_chapters: row.min_chapters,
            max_chapters: row.max_chapters,
            default_chapters: row.default_chapters,
            max_categories: row.max_categories,
            max_tags: row.max_tags,
            max_active_jobs_per_user: row.max_active_jobs_per_user,
            daily_job_limit: row.daily_job_limit,
            max_top_up_attempts: row.max_top_up_attempts,
            job_timeout_minutes: row.job_timeout_minutes,
            test_max_chars_per_chapter: row.test_max_chars_per_chapter,
            auto_submit: row.auto_submit,
        }
    }
}

/// One generation job.
#[derive(Debug, Serialize, ToSchema)]
pub struct AiJobDto {
    pub id: String,
    pub user_id: i64,
    pub status: String,
    pub attempt: i64,
    pub chapter_count: i64,
    pub words_per_chapter: i64,
    pub generated_chapters: i64,
    pub progress: i64,
    pub coin_cost: i64,
    pub refund_coins: i64,
    pub story_id: Option<i64>,
    pub error_detail: Option<String>,
    pub is_test: bool,
    #[schema(value_type = Object)]
    pub brief: Value,
    #[schema(value_type = Object)]
    pub price_snapshot: Value,
    pub created_at: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
}

impl AiJobDto {
    pub fn from_row(row: &JobRow) -> Self {
        Self {
            id: row.id.clone(),
            user_id: row.user_id,
            status: row.status.clone(),
            attempt: row.attempt,
            chapter_count: row.chapter_count,
            words_per_chapter: row.words_per_chapter,
            generated_chapters: row.generated_chapters,
            progress: row.progress,
            coin_cost: row.coin_cost,
            refund_coins: row.refund_coins,
            story_id: row.story_id,
            error_detail: row.error_detail.clone(),
            is_test: row.is_test,
            brief: row.brief_json(),
            price_snapshot: row.price_json(),
            created_at: row.created_at.to_string(),
            started_at: row.started_at.map(|value| value.to_string()),
            completed_at: row.completed_at.map(|value| value.to_string()),
        }
    }
}

/// The admin view of a job: the same row plus the keys an operator needs.
#[derive(Debug, Serialize, ToSchema)]
pub struct AiAdminJobDto {
    #[serde(flatten)]
    pub job: AiJobDto,
    pub idempotency_key: String,
    pub workflow_execution_id: Option<String>,
}

impl AiAdminJobDto {
    pub fn from_row(row: &JobRow) -> Self {
        Self {
            job: AiJobDto::from_row(row),
            idempotency_key: row.idempotency_key.clone(),
            workflow_execution_id: row.workflow_execution_id.clone(),
        }
    }
}

/// `GET /ai-stories/config`.
#[derive(Debug, Serialize, ToSchema)]
pub struct AiConfigDto {
    pub enabled: bool,
    pub test_mode: bool,
    pub is_admin: bool,
    pub balance: i64,
    pub prices: Vec<AiPriceDto>,
    pub settings: AiSettingsDto,
}

/// `POST /ai-stories/jobs`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AiJobCreate {
    pub idempotency_key: String,
    pub topic: String,
    #[serde(default)]
    pub style: Option<String>,
    pub chapter_count: i64,
    pub words_per_chapter: i64,
    #[serde(default)]
    pub category_ids: Vec<i64>,
    #[serde(default)]
    pub tag_ids: Vec<i64>,
    #[serde(default = "default_true")]
    pub first_chapter_free: bool,
    #[serde(default)]
    pub chapter_price_coins: i64,
}

fn default_true() -> bool {
    true
}

/// One chapter of a generation result.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AiChapterResult {
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub content_warning: Option<String>,
}

/// `POST /ai-stories/jobs/{id}/result`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AiResultRequest {
    #[serde(default)]
    pub attempt: Option<i64>,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    pub chapters: Vec<AiChapterResult>,
    #[serde(default)]
    pub category_ids: Vec<i64>,
    #[serde(default)]
    pub tag_ids: Vec<i64>,
    #[serde(default)]
    pub workflow_execution_id: Option<String>,
}

/// `POST …/start`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct AiStartRequest {
    #[serde(default)]
    pub workflow_execution_id: Option<String>,
}

/// `POST …/progress`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AiProgressRequest {
    pub generated_chapters: i64,
    #[serde(default)]
    pub workflow_execution_id: Option<String>,
}

/// `POST …/failure`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AiFailureRequest {
    pub error_detail: String,
    #[serde(default)]
    pub workflow_execution_id: Option<String>,
}

/// `PATCH /admin/ai-stories/prices`: one tier.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AiPriceUpdate {
    pub word_count: i64,
    pub coins_per_chapter: i64,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

/// `PATCH /admin/ai-stories/prices`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AiPricesUpdate {
    pub prices: Vec<AiPriceUpdate>,
}

/// `PATCH /admin/ai-stories/settings`: every field optional so one axis can move alone.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct AiSettingsUpdate {
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub test_mode: Option<bool>,
    #[serde(default)]
    pub min_chapters: Option<i64>,
    #[serde(default)]
    pub max_chapters: Option<i64>,
    #[serde(default)]
    pub default_chapters: Option<i64>,
    #[serde(default)]
    pub max_categories: Option<i64>,
    #[serde(default)]
    pub max_tags: Option<i64>,
    #[serde(default)]
    pub max_active_jobs_per_user: Option<i64>,
    #[serde(default)]
    pub daily_job_limit: Option<i64>,
    #[serde(default)]
    pub max_top_up_attempts: Option<i64>,
    #[serde(default)]
    pub job_timeout_minutes: Option<i64>,
    #[serde(default)]
    pub test_max_chars_per_chapter: Option<i64>,
    #[serde(default)]
    pub auto_submit: Option<bool>,
}

/// `POST /admin/ai-stories/jobs/{id}/refund`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AiRefundRequest {
    #[serde(default)]
    pub amount: Option<i64>,
    pub reason: String,
}
