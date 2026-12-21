//! Paid AI story generation: pricing, the wallet charge, the job lifecycle and the n8n callbacks.
//!
//! The money side is one rule: the job is charged **once** through `repo::wallet::apply` under
//! `ai_story:{job_id}:charge`, and a refund can never exceed what is left of that charge. The
//! generation side is a state machine (`queued → running → awaiting_top_up → completed`), and every
//! callback is idempotent because n8n retries.
//!
//! Ported from `app/services/ai_generation.py`.

use kuytu_core::error::ApiError;
use serde_json::json;
use sqlx::MySqlPool;

use crate::dto::ai_generation::{
    AiAdminJobDto, AiChapterResult, AiConfigDto, AiFailureRequest, AiJobCreate, AiJobDto,
    AiPriceDto, AiPriceUpdate, AiProgressRequest, AiRefundRequest, AiResultRequest, AiSettingsDto,
    AiSettingsUpdate, AiStartRequest,
};
use crate::model::ai_generation::{
    JOB_AWAITING_TOP_UP, JOB_CANCELLED, JOB_COMPLETED, JOB_EXPIRED, JOB_FAILED,
    JOB_PARTIALLY_COMPLETED, JOB_QUEUED, JOB_RUNNING, JobRow,
};
use crate::repo::ai_generation as ai_repo;
use crate::repo::wallet::{self, LedgerEntry};
use crate::repo::{chapter as chapter_repo, story as story_repo};
use crate::service::validation;

/// The ledger transaction types this feature writes.
const TX_CHARGE: &str = "ai_story_generation";
const TX_REFUND: &str = "ai_story_refund";
/// The outbox event n8n listens on.
const EVENT_GENERATION_REQUESTED: &str = "story.generation_requested";

/// `GET /ai-stories/config` — prices, limits, test mode and the caller's balance.
pub async fn config(pool: &MySqlPool, user_id: i64) -> Result<AiConfigDto, ApiError> {
    let settings = ai_repo::settings(pool).await.map_err(ApiError::internal)?;
    let prices = ai_repo::prices(pool).await.map_err(ApiError::internal)?;
    let balance = wallet::balance(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    let role = crate::repo::user::get_by_id(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .map(|row| row.role)
        .unwrap_or_default();
    Ok(AiConfigDto {
        enabled: settings.enabled,
        test_mode: settings.test_mode,
        is_admin: role == "admin",
        balance,
        prices: prices
            .iter()
            .filter(|price| price.is_active)
            .map(AiPriceDto::from_row)
            .collect(),
        settings: AiSettingsDto::from(&settings),
    })
}

/// The active categories and tags a job may name, plus the limit checks.
async fn validate_taxonomy(
    pool: &MySqlPool,
    category_ids: &[i64],
    tag_ids: &[i64],
    max_categories: i64,
    max_tags: i64,
) -> Result<(), ApiError> {
    let unique_categories: Vec<i64> = dedupe(category_ids);
    let unique_tags: Vec<i64> = dedupe(tag_ids);
    if unique_categories.len() as i64 > max_categories {
        return Err(ApiError::validation(format!(
            "At most {max_categories} categories are allowed"
        )));
    }
    if unique_tags.len() as i64 > max_tags {
        return Err(ApiError::validation(format!(
            "At most {max_tags} tags are allowed"
        )));
    }
    let active_categories = crate::repo::story::count_active_categories(pool, &unique_categories)
        .await
        .map_err(ApiError::internal)?;
    if active_categories != unique_categories.len() as i64 {
        return Err(ApiError::validation("Unknown or inactive category"));
    }
    let active_tags = crate::repo::story::count_active_tags(pool, &unique_tags)
        .await
        .map_err(ApiError::internal)?;
    if active_tags != unique_tags.len() as i64 {
        return Err(ApiError::validation("Unknown or inactive tag"));
    }
    Ok(())
}

/// Keep the first occurrence of each id, in order.
fn dedupe(values: &[i64]) -> Vec<i64> {
    let mut seen = Vec::new();
    for value in values {
        if !seen.contains(value) {
            seen.push(*value);
        }
    }
    seen
}

/// `POST /ai-stories/jobs` — charge the wallet, create the job and queue the event.
pub async fn create_job(
    pool: &MySqlPool,
    user_id: i64,
    body: &AiJobCreate,
) -> Result<AiJobDto, ApiError> {
    if !(8..=120).contains(&body.idempotency_key.len()) {
        return Err(
            ApiError::validation("String should have at least 8 characters")
                .with_field("idempotency_key"),
        );
    }
    // A retried request answers the job it already created.
    if let Some(existing) = ai_repo::job_by_key(pool, &body.idempotency_key)
        .await
        .map_err(ApiError::internal)?
    {
        if existing.user_id != user_id {
            return Err(ApiError::conflict(
                "Idempotency key belongs to another user",
            ));
        }
        return Ok(AiJobDto::from_row(&existing));
    }

    let settings = ai_repo::settings(pool).await.map_err(ApiError::internal)?;
    let role = crate::repo::user::get_by_id(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .map(|row| row.role)
        .unwrap_or_default();
    let is_admin = role == "admin";
    if !settings.enabled {
        return Err(ApiError::conflict("AI story generation is disabled")
            .with_code("AI_GENERATION_DISABLED"));
    }
    if settings.test_mode && !is_admin {
        return Err(
            ApiError::conflict("AI story generation is in admin test mode")
                .with_code("AI_GENERATION_TEST_MODE"),
        );
    }
    if body.chapter_count < settings.min_chapters || body.chapter_count > settings.max_chapters {
        return Err(ApiError::validation(format!(
            "Chapter count must be between {} and {}",
            settings.min_chapters, settings.max_chapters
        ))
        .with_field("chapter_count"));
    }
    if ![500, 1000, 1500, 2000].contains(&body.words_per_chapter) {
        return Err(
            ApiError::validation("Input should be 500, 1000, 1500 or 2000")
                .with_field("words_per_chapter"),
        );
    }
    let topic = validation::sanitize_multiline(&body.topic)
        .map_err(|message| ApiError::validation(message).with_field("topic"))?;
    if topic.chars().count() < 10 {
        return Err(
            ApiError::validation("String should have at least 10 characters").with_field("topic"),
        );
    }
    if topic.chars().count() > 2000 {
        return Err(
            ApiError::validation("String should have at most 2000 characters").with_field("topic"),
        );
    }
    let style = match body.style.as_deref() {
        Some(value) => Some(
            validation::sanitize_line(value)
                .map_err(|message| ApiError::validation(message).with_field("style"))?,
        ),
        None => None,
    };

    validate_taxonomy(
        pool,
        &body.category_ids,
        &body.tag_ids,
        settings.max_categories,
        settings.max_tags,
    )
    .await?;

    let price = ai_repo::price_for_words(pool, body.words_per_chapter)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.is_active)
        .ok_or_else(|| {
            ApiError::validation("The selected word tier is not priced")
                .with_code("AI_GENERATION_PRICE")
        })?;

    let active = ai_repo::count_active(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    if active >= settings.max_active_jobs_per_user {
        return Err(
            ApiError::conflict("You already have an active AI story job")
                .with_code("AI_GENERATION_LIMIT"),
        );
    }
    let day_start = chrono::Utc::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .unwrap_or_default();
    let daily = ai_repo::count_created_since(pool, user_id, day_start)
        .await
        .map_err(ApiError::internal)?;
    if daily >= settings.daily_job_limit {
        return Err(
            ApiError::conflict("Daily AI story limit reached").with_code("AI_GENERATION_LIMIT")
        );
    }

    let is_test = settings.test_mode;
    let total = if is_test {
        0
    } else {
        price.coins_per_chapter * body.chapter_count
    };
    let job_id = uuid::Uuid::new_v4().to_string();
    let category_ids = dedupe(&body.category_ids);
    let tag_ids = dedupe(&body.tag_ids);
    let brief = json!({
        "topic": topic,
        "style": style,
        "first_chapter_free": body.first_chapter_free,
        "chapter_price_coins": body.chapter_price_coins,
        "category_ids": category_ids,
        "tag_ids": tag_ids,
    });
    let price_snapshot = json!({
        "word_count": price.word_count,
        "coins_per_chapter": price.coins_per_chapter,
        "chapter_count": body.chapter_count,
        "total": total,
    });

    if total > 0 {
        let charge = wallet::apply(
            pool,
            &LedgerEntry {
                user_id,
                amount: -total,
                kind: TX_CHARGE,
                idempotency_key: &format!("ai_story:{job_id}:charge"),
                reference_type: Some("ai_story_job"),
                reference_id: None,
            },
        )
        .await
        .map_err(ApiError::internal)?;
        if let Err(insufficient) = charge {
            return Err(ApiError::new(
                http::StatusCode::PAYMENT_REQUIRED,
                "COIN_INSUFFICIENT",
                format!(
                    "You need {} coins but only {} are available",
                    insufficient.required, insufficient.available
                ),
            ));
        }
    }

    let job = ai_repo::create_job(
        pool,
        &job_id,
        user_id,
        &brief,
        body.chapter_count,
        body.words_per_chapter,
        &price_snapshot,
        total,
        &body.idempotency_key,
        is_test,
    )
    .await
    .map_err(ApiError::internal)?;

    queue_generation(
        pool,
        &job,
        "initial",
        job.chapter_count,
        if is_test {
            Some(settings.test_max_chars_per_chapter)
        } else {
            None
        },
        Vec::new(),
    )
    .await?;
    Ok(AiJobDto::from_row(&job))
}

/// `GET /ai-stories/jobs` — the caller's own jobs, newest first.
pub async fn list_jobs(pool: &MySqlPool, user_id: i64) -> Result<Vec<AiJobDto>, ApiError> {
    let rows = ai_repo::jobs_for_user(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows.iter().map(AiJobDto::from_row).collect())
}

/// `GET /ai-stories/jobs/{id}` — another account's job is a 404, not a 403.
pub async fn job(pool: &MySqlPool, user_id: i64, job_id: &str) -> Result<AiJobDto, ApiError> {
    let row = ai_repo::job(pool, job_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.user_id == user_id)
        .ok_or_else(|| ApiError::not_found("AI story job"))?;
    Ok(AiJobDto::from_row(&row))
}

/// `POST /ai-stories/jobs/{id}/cancel` — only a queued job can be cancelled, and it is refunded in
/// full.
pub async fn cancel_job(
    pool: &MySqlPool,
    user_id: i64,
    job_id: &str,
) -> Result<AiJobDto, ApiError> {
    let row = ai_repo::job(pool, job_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.user_id == user_id)
        .ok_or_else(|| ApiError::not_found("AI story job"))?;
    if row.status != JOB_QUEUED {
        return Err(ApiError::conflict("Only queued jobs can be cancelled")
            .with_code("AI_GENERATION_STALE"));
    }
    refund(pool, &row, row.coin_cost, "cancelled").await?;
    let updated = ai_repo::update_job(
        pool,
        job_id,
        &ai_repo::JobChanges {
            status: Some(JOB_CANCELLED.to_owned()),
            completed_at: Some(Some(chrono::Utc::now().naive_utc())),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("AI story job"))?;
    Ok(AiJobDto::from_row(&updated))
}

/// `POST …/start` — idempotent while the job is already running.
pub async fn start_job(
    pool: &MySqlPool,
    job_id: &str,
    body: Option<&AiStartRequest>,
) -> Result<AiJobDto, ApiError> {
    let row = ai_repo::job(pool, job_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("AI story job"))?;
    if row.status == JOB_RUNNING {
        return Ok(AiJobDto::from_row(&row));
    }
    if row.status != JOB_QUEUED {
        return Err(ApiError::conflict("Job is not queued").with_code("AI_GENERATION_STALE"));
    }
    let updated = ai_repo::update_job(
        pool,
        job_id,
        &ai_repo::JobChanges {
            status: Some(JOB_RUNNING.to_owned()),
            started_at: Some(Some(chrono::Utc::now().naive_utc())),
            workflow_execution_id: body
                .and_then(|value| value.workflow_execution_id.clone())
                .map(Some),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("AI story job"))?;
    Ok(AiJobDto::from_row(&updated))
}

/// `POST …/progress` — a chapter counter the UI can show while n8n works.
pub async fn progress(
    pool: &MySqlPool,
    job_id: &str,
    body: &AiProgressRequest,
) -> Result<AiJobDto, ApiError> {
    let row = ai_repo::job(pool, job_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("AI story job"))?;
    if row.status != JOB_RUNNING && row.status != JOB_AWAITING_TOP_UP {
        return Err(ApiError::conflict("Job is not running").with_code("AI_GENERATION_STALE"));
    }
    let updated = ai_repo::update_job(
        pool,
        job_id,
        &ai_repo::JobChanges {
            progress: Some(body.generated_chapters.min(row.chapter_count)),
            workflow_execution_id: body.workflow_execution_id.clone().map(Some),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("AI story job"))?;
    Ok(AiJobDto::from_row(&updated))
}

/// `POST …/failure` — refund the chapters that were never delivered.
pub async fn fail_job(
    pool: &MySqlPool,
    job_id: &str,
    body: &AiFailureRequest,
) -> Result<AiJobDto, ApiError> {
    let row = ai_repo::job(pool, job_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("AI story job"))?;
    if matches!(
        row.status.as_str(),
        JOB_FAILED | JOB_EXPIRED | JOB_CANCELLED
    ) {
        return Ok(AiJobDto::from_row(&row));
    }
    if ![JOB_QUEUED, JOB_RUNNING, JOB_AWAITING_TOP_UP].contains(&row.status.as_str()) {
        return Err(ApiError::conflict("Job is already finished").with_code("AI_GENERATION_STALE"));
    }
    let updated = ai_repo::update_job(
        pool,
        job_id,
        &ai_repo::JobChanges {
            error_detail: Some(Some(body.error_detail.chars().take(4000).collect())),
            workflow_execution_id: body.workflow_execution_id.clone().map(Some),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("AI story job"))?;
    finish_short(pool, &updated, JOB_FAILED).await
}

/// `POST …/result` — create the story (first call) or append the missing chapters (a top-up).
pub async fn process_result(
    pool: &MySqlPool,
    job_id: &str,
    body: &AiResultRequest,
) -> Result<AiJobDto, ApiError> {
    let job = ai_repo::job(pool, job_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("AI story job"))?;
    let attempt = body.attempt.unwrap_or(job.attempt);

    if matches!(
        job.status.as_str(),
        JOB_COMPLETED | JOB_PARTIALLY_COMPLETED | JOB_FAILED
    ) {
        if job.last_result_attempt == Some(attempt) && job.story_id.is_some() {
            return Ok(AiJobDto::from_row(&job));
        }
        return Err(ApiError::conflict("Job is already finished").with_code("AI_GENERATION_STALE"));
    }
    if job.status != JOB_RUNNING && job.status != JOB_AWAITING_TOP_UP {
        return Err(ApiError::conflict("Job is not running").with_code("AI_GENERATION_STALE"));
    }
    if attempt != job.attempt {
        return Err(ApiError::conflict("Stale generation attempt").with_code("AI_GENERATION_STALE"));
    }
    if job.last_result_attempt == Some(attempt) {
        return Ok(AiJobDto::from_row(&job));
    }

    let settings = ai_repo::settings(pool).await.map_err(ApiError::internal)?;
    let title = validation::sanitize_line(&body.title)
        .map_err(|message| ApiError::validation(message).with_field("title"))?;
    if title.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("title"),
        );
    }
    let description = match body.description.as_deref() {
        Some(value) => Some(
            validation::sanitize_multiline(value)
                .map_err(|message| ApiError::validation(message).with_field("description"))?,
        ),
        None => None,
    };
    if body.chapters.is_empty() {
        return Err(ApiError::validation("List should have at least 1 item").with_field("chapters"));
    }

    // A test job stores at most `test_max_chars_per_chapter` characters per chapter.
    let mut chapters: Vec<AiChapterResult> = Vec::with_capacity(body.chapters.len());
    for chapter in &body.chapters {
        let chapter_title = validation::sanitize_line(&chapter.title)
            .map_err(|message| ApiError::validation(message).with_field("chapters"))?;
        let mut content = validation::sanitize_multiline(&chapter.content)
            .map_err(|message| ApiError::validation(message).with_field("chapters"))?;
        if job.is_test {
            content = content
                .chars()
                .take(settings.test_max_chars_per_chapter.max(0) as usize)
                .collect();
        }
        chapters.push(AiChapterResult {
            title: chapter_title,
            content,
            content_warning: chapter.content_warning.clone(),
        });
    }

    let remaining = (job.chapter_count - job.generated_chapters).max(0) as usize;
    let new_chapters: Vec<AiChapterResult> = chapters.into_iter().take(remaining).collect();

    let mut story_id = job.story_id;
    if !new_chapters.is_empty() {
        let story = match story_id {
            Some(existing_id) => story_repo::get_by_id(pool, existing_id)
                .await
                .map_err(ApiError::internal)?
                .filter(|row| row.deleted_at.is_none())
                .ok_or_else(|| {
                    ApiError::conflict("Generated story no longer exists").with_code("CONFLICT")
                })?,
            None => {
                let brief = job.brief_json();
                let created = story_repo::create_draft(
                    pool,
                    job.user_id,
                    &title,
                    description.as_deref(),
                    None,
                    true,
                )
                .await
                .map_err(ApiError::internal)?;
                apply_brief_taxonomy(pool, &created.id, &brief, body).await?;
                story_id = Some(created.id);
                created
            }
        };
        append_chapters(pool, &story, &job, &new_chapters).await?;
    }

    let generated = job.generated_chapters + new_chapters.len() as i64;
    let completed = generated >= job.chapter_count;
    let mut changes = ai_repo::JobChanges {
        generated_chapters: Some(generated),
        progress: Some(generated),
        last_result_attempt: Some(Some(attempt)),
        story_id: Some(story_id),
        workflow_execution_id: body.workflow_execution_id.clone().map(Some),
        ..Default::default()
    };
    if completed {
        changes.status = Some(JOB_COMPLETED.to_owned());
        changes.completed_at = Some(Some(chrono::Utc::now().naive_utc()));
    }

    let updated = ai_repo::update_job(pool, job_id, &changes)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("AI story job"))?;

    if completed {
        auto_submit(pool, &updated, &settings).await?;
        return Ok(AiJobDto::from_row(&updated));
    }

    if attempt < settings.max_top_up_attempts {
        let missing = updated.chapter_count - updated.generated_chapters;
        let existing = existing_chapter_summaries(pool, updated.story_id).await?;
        let next = ai_repo::update_job(
            pool,
            job_id,
            &ai_repo::JobChanges {
                attempt: Some(attempt + 1),
                status: Some(JOB_AWAITING_TOP_UP.to_owned()),
                ..Default::default()
            },
        )
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("AI story job"))?;
        queue_generation(
            pool,
            &next,
            "top_up",
            missing,
            if next.is_test {
                Some(settings.test_max_chars_per_chapter)
            } else {
                None
            },
            existing,
        )
        .await?;
        return Ok(AiJobDto::from_row(&next));
    }

    finish_short(pool, &updated, JOB_PARTIALLY_COMPLETED).await
}

/// Attach the brief's categories and tags, keeping only ones that were allowed at creation time.
async fn apply_brief_taxonomy(
    pool: &MySqlPool,
    story_id: &i64,
    brief: &serde_json::Value,
    body: &AiResultRequest,
) -> Result<(), ApiError> {
    let ids = |key: &str, fallback: &[i64]| -> Vec<i64> {
        let from_brief: Vec<i64> = brief
            .get(key)
            .and_then(serde_json::Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(serde_json::Value::as_i64)
                    .collect()
            })
            .unwrap_or_default();
        if from_brief.is_empty() {
            dedupe(fallback)
        } else {
            dedupe(&from_brief)
        }
    };
    let categories = ids("category_ids", &body.category_ids);
    let tags = ids("tag_ids", &body.tag_ids);
    story_repo::set_categories(pool, *story_id, &categories)
        .await
        .map_err(ApiError::internal)?;
    story_repo::set_tags(pool, *story_id, &tags)
        .await
        .map_err(ApiError::internal)?;
    Ok(())
}

/// Append the delivered chapters as drafts; the first chapter is free when the brief says so.
async fn append_chapters(
    pool: &MySqlPool,
    story: &crate::model::story::StoryRow,
    job: &JobRow,
    chapters: &[AiChapterResult],
) -> Result<(), ApiError> {
    let brief = job.brief_json();
    let first_free = brief
        .get("first_chapter_free")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let price = brief
        .get("chapter_price_coins")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    let ordering = chapter_repo::next_ordering(pool, story.id)
        .await
        .map_err(ApiError::internal)?;
    for (offset, item) in chapters.iter().enumerate() {
        let number = ordering + offset as i64;
        let free = (first_free && number == 1) || price <= 0;
        let word_count = item.content.split_whitespace().count() as i64;
        chapter_repo::create(
            pool,
            story.id,
            &item.title,
            &item.content,
            item.content_warning.as_deref(),
            number,
            free,
            if free { 0 } else { price },
            word_count,
        )
        .await
        .map_err(ApiError::internal)?;
    }
    crate::service::word_count::refresh(pool, story.id).await?;
    Ok(())
}

/// What already exists, so a top-up prompt can continue the story.
async fn existing_chapter_summaries(
    pool: &MySqlPool,
    story_id: Option<i64>,
) -> Result<Vec<serde_json::Value>, ApiError> {
    let Some(story_id) = story_id else {
        return Ok(Vec::new());
    };
    // The prompt carries the author's own chapters, drafts included.
    let filters = chapter_repo::ChapterFilters {
        story_id,
        visible_only: false,
    };
    let chapters = chapter_repo::list_by_story(pool, &filters, 0, 100)
        .await
        .map_err(ApiError::internal)?;
    Ok(chapters
        .iter()
        .map(|chapter| {
            json!({
                "chapter_id": chapter.id,
                "title": chapter.title,
                "ordering": chapter.ordering,
                "summary": chapter.content.chars().take(300).collect::<String>(),
            })
        })
        .collect())
}

/// Submit the finished story for review when the settings say so.
///
/// A generated story must never make the callback fail, so a refused submission is swallowed: the
/// author can still submit it by hand.
async fn auto_submit(
    pool: &MySqlPool,
    job: &JobRow,
    settings: &crate::model::ai_generation::SettingsRow,
) -> Result<(), ApiError> {
    if job.is_test || !settings.auto_submit || job.story_id.is_none() || job.generated_chapters <= 0
    {
        return Ok(());
    }
    let Some(story_id) = job.story_id else {
        return Ok(());
    };
    if let Err(error) = crate::service::story::submit(pool, story_id, job.user_id).await {
        tracing::warn!(error = %error, story_id, "AI story auto-submit refused");
    }
    Ok(())
}

/// Finish a job short of its chapter count: the missing chapters are refunded.
async fn finish_short(pool: &MySqlPool, job: &JobRow, status: &str) -> Result<AiJobDto, ApiError> {
    let missing = (job.chapter_count - job.generated_chapters).max(0);
    if missing > 0 {
        let per_chapter = job
            .price_json()
            .get("coins_per_chapter")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        refund(pool, job, missing * per_chapter, status).await?;
    }
    let status = if job.generated_chapters <= 0 && status == JOB_PARTIALLY_COMPLETED {
        JOB_FAILED
    } else {
        status
    };
    let updated = ai_repo::update_job(
        pool,
        &job.id,
        &ai_repo::JobChanges {
            status: Some(status.to_owned()),
            completed_at: Some(Some(chrono::Utc::now().naive_utc())),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("AI story job"))?;
    let settings = ai_repo::settings(pool).await.map_err(ApiError::internal)?;
    auto_submit(pool, &updated, &settings).await?;
    Ok(AiJobDto::from_row(&updated))
}

/// Refund what is left of the charge, never more.
async fn refund(
    pool: &MySqlPool,
    job: &JobRow,
    amount: i64,
    reason: &str,
) -> Result<i64, ApiError> {
    if amount <= 0 || job.coin_cost <= 0 {
        return Ok(0);
    }
    let amount = amount.min(job.coin_cost - job.refund_coins);
    if amount <= 0 {
        return Ok(0);
    }
    let applied = wallet::apply(
        pool,
        &LedgerEntry {
            user_id: job.user_id,
            amount,
            kind: TX_REFUND,
            idempotency_key: &format!(
                "ai_story:{}:refund:{reason}:{}",
                job.id,
                job.refund_coins + amount
            ),
            reference_type: Some("ai_story_job"),
            reference_id: None,
        },
    )
    .await
    .map_err(ApiError::internal)?;
    applied.map_err(|insufficient| {
        ApiError::internal(format!(
            "refund refused: {} of {} available",
            insufficient.required, insufficient.available
        ))
    })?;
    ai_repo::update_job(
        pool,
        &job.id,
        &ai_repo::JobChanges {
            refund_coins: Some(job.refund_coins + amount),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(amount)
}

/// Queue `story.generation_requested` for n8n, unless the channel is off.
async fn queue_generation(
    pool: &MySqlPool,
    job: &JobRow,
    mode: &str,
    requested_chapters: i64,
    max_chars_per_chapter: Option<i64>,
    existing_chapters: Vec<serde_json::Value>,
) -> Result<(), ApiError> {
    if !crate::repo::settings::integration_enabled(pool, "n8n")
        .await
        .map_err(ApiError::internal)?
    {
        return Ok(());
    }
    let brief = job.brief_json();
    let price = job.price_json();
    let data = json!({
        "job_id": job.id,
        "user_id": job.user_id,
        "mode": mode,
        "attempt": job.attempt,
        "chapter_count": job.chapter_count,
        "requested_chapters": requested_chapters,
        "words_per_chapter": job.words_per_chapter,
        "topic": brief.get("topic"),
        "style": brief.get("style"),
        "category_ids": brief.get("category_ids"),
        "tag_ids": brief.get("tag_ids"),
        "coin_cost": job.coin_cost,
        "is_test": job.is_test,
        "max_chars_per_chapter": max_chars_per_chapter,
        "existing_chapters": existing_chapters,
        "chapter_price_coins": brief.get("chapter_price_coins"),
        "first_chapter_free": brief.get("first_chapter_free"),
        "price": price,
    });
    crate::repo::outbox::enqueue(
        pool,
        EVENT_GENERATION_REQUESTED,
        &data,
        Some(&format!("ai_story:{}:{mode}:{}", job.id, job.attempt)),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(())
}

// ── Admin ──────────────────────────────────────────────────────────────────

/// `GET /admin/ai-stories/prices` — the whole matrix.
pub async fn admin_prices(pool: &MySqlPool) -> Result<Vec<AiPriceDto>, ApiError> {
    let rows = ai_repo::prices(pool).await.map_err(ApiError::internal)?;
    Ok(rows.iter().map(AiPriceDto::from_row).collect())
}

/// `PATCH /admin/ai-stories/prices` — upsert the tiers the caller sent.
pub async fn update_prices(
    pool: &MySqlPool,
    actor_id: i64,
    prices: &[AiPriceUpdate],
) -> Result<Vec<AiPriceDto>, ApiError> {
    if prices.is_empty() {
        return Err(ApiError::validation("List should have at least 1 item").with_field("prices"));
    }
    if prices.len() > 20 {
        return Err(ApiError::validation("List should have at most 20 items").with_field("prices"));
    }
    for price in prices {
        if !(100..=20000).contains(&price.word_count) {
            return Err(ApiError::validation(
                "Input should be greater than or equal to 100 and less than or equal to 20000",
            )
            .with_field("word_count"));
        }
        if !(0..=10000).contains(&price.coins_per_chapter) {
            return Err(ApiError::validation(
                "Input should be greater than or equal to 0 and less than or equal to 10000",
            )
            .with_field("coins_per_chapter"));
        }
        ai_repo::upsert_price(
            pool,
            price.word_count,
            price.coins_per_chapter,
            price.is_active,
            actor_id,
        )
        .await
        .map_err(ApiError::internal)?;
    }
    crate::repo::audit::create(
        pool,
        actor_id,
        "ai_generation_prices_update",
        "ai_generation_prices",
        0,
        &json!({ "prices": prices.iter().map(|price| json!({
            "word_count": price.word_count,
            "coins_per_chapter": price.coins_per_chapter,
            "is_active": price.is_active,
        })).collect::<Vec<_>>() }),
    )
    .await
    .map_err(ApiError::internal)?;
    admin_prices(pool).await
}

/// `GET /admin/ai-stories/settings`.
pub async fn admin_settings(pool: &MySqlPool) -> Result<AiSettingsDto, ApiError> {
    let row = ai_repo::settings(pool).await.map_err(ApiError::internal)?;
    Ok(AiSettingsDto::from(&row))
}

/// `PATCH /admin/ai-stories/settings` — one axis at a time, with the ordering rules enforced.
pub async fn update_settings(
    pool: &MySqlPool,
    actor_id: i64,
    body: &AiSettingsUpdate,
) -> Result<AiSettingsDto, ApiError> {
    let mut row = ai_repo::settings(pool).await.map_err(ApiError::internal)?;
    let bounds = [
        ("min_chapters", body.min_chapters, 1, 100),
        ("max_chapters", body.max_chapters, 1, 100),
        ("default_chapters", body.default_chapters, 1, 100),
        ("max_categories", body.max_categories, 1, 10),
        ("max_tags", body.max_tags, 1, 30),
        (
            "max_active_jobs_per_user",
            body.max_active_jobs_per_user,
            1,
            10,
        ),
        ("daily_job_limit", body.daily_job_limit, 1, 100),
        ("max_top_up_attempts", body.max_top_up_attempts, 0, 5),
        ("job_timeout_minutes", body.job_timeout_minutes, 5, 240),
        (
            "test_max_chars_per_chapter",
            body.test_max_chars_per_chapter,
            20,
            5000,
        ),
    ];
    for (field, value, low, high) in bounds {
        if let Some(value) = value
            && (value < low || value > high)
        {
            return Err(ApiError::validation(format!(
                "Input should be greater than or equal to {low} and less than or equal to {high}"
            ))
            .with_field(field));
        }
    }
    if let Some(value) = body.enabled {
        row.enabled = value;
    }
    if let Some(value) = body.test_mode {
        row.test_mode = value;
    }
    if let Some(value) = body.min_chapters {
        row.min_chapters = value;
    }
    if let Some(value) = body.max_chapters {
        row.max_chapters = value;
    }
    if let Some(value) = body.default_chapters {
        row.default_chapters = value;
    }
    if let Some(value) = body.max_categories {
        row.max_categories = value;
    }
    if let Some(value) = body.max_tags {
        row.max_tags = value;
    }
    if let Some(value) = body.max_active_jobs_per_user {
        row.max_active_jobs_per_user = value;
    }
    if let Some(value) = body.daily_job_limit {
        row.daily_job_limit = value;
    }
    if let Some(value) = body.max_top_up_attempts {
        row.max_top_up_attempts = value;
    }
    if let Some(value) = body.job_timeout_minutes {
        row.job_timeout_minutes = value;
    }
    if let Some(value) = body.test_max_chars_per_chapter {
        row.test_max_chars_per_chapter = value;
    }
    if let Some(value) = body.auto_submit {
        row.auto_submit = value;
    }
    if row.min_chapters > row.max_chapters {
        return Err(
            ApiError::validation("min_chapters cannot exceed max_chapters")
                .with_field("min_chapters"),
        );
    }
    if row.default_chapters < row.min_chapters || row.default_chapters > row.max_chapters {
        row.default_chapters = row
            .default_chapters
            .clamp(row.min_chapters, row.max_chapters);
    }
    ai_repo::save_settings(pool, &row, actor_id)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "ai_generation_settings_update",
        "ai_generation_settings",
        1,
        &json!({
            "enabled": body.enabled,
            "test_mode": body.test_mode,
            "min_chapters": body.min_chapters,
            "max_chapters": body.max_chapters,
            "default_chapters": body.default_chapters,
            "max_categories": body.max_categories,
            "max_tags": body.max_tags,
            "max_active_jobs_per_user": body.max_active_jobs_per_user,
            "daily_job_limit": body.daily_job_limit,
            "max_top_up_attempts": body.max_top_up_attempts,
            "job_timeout_minutes": body.job_timeout_minutes,
            "test_max_chars_per_chapter": body.test_max_chars_per_chapter,
            "auto_submit": body.auto_submit,
        }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(AiSettingsDto::from(&row))
}

/// `GET /admin/ai-stories/jobs` — every job, optionally by status, one page at a time.
pub async fn admin_jobs(
    pool: &MySqlPool,
    status: Option<&str>,
    skip: u64,
    limit: u64,
) -> Result<(Vec<AiAdminJobDto>, i64), ApiError> {
    let rows = ai_repo::all_jobs(pool, status, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = ai_repo::jobs_total(pool, status)
        .await
        .map_err(ApiError::internal)?;
    let items: Vec<AiAdminJobDto> = rows.iter().map(AiAdminJobDto::from_row).collect();
    Ok((items, total))
}

/// `POST /admin/ai-stories/jobs/{id}/refund` — refund what is left, or a smaller amount.
pub async fn admin_refund(
    pool: &MySqlPool,
    actor_id: i64,
    job_id: &str,
    body: &AiRefundRequest,
) -> Result<AiJobDto, ApiError> {
    let job = ai_repo::job(pool, job_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("AI story job"))?;
    if body.reason.trim().chars().count() < 3 {
        return Err(
            ApiError::validation("String should have at least 3 characters").with_field("reason"),
        );
    }
    let remaining = (job.coin_cost - job.refund_coins).max(0);
    let requested = body
        .amount
        .map_or(remaining, |amount| amount.min(remaining));
    if requested <= 0 {
        return Err(ApiError::conflict("Nothing left to refund").with_code("AI_GENERATION_LIMIT"));
    }
    refund(pool, &job, requested, "admin").await?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "ai_generation_refund",
        "ai_story_job",
        0,
        &json!({ "job_id": job.id, "amount": requested, "reason": body.reason }),
    )
    .await
    .map_err(ApiError::internal)?;
    let updated = ai_repo::job(pool, job_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("AI story job"))?;
    Ok(AiJobDto::from_row(&updated))
}

// ── Timeout sweep (the worker's half) ─────────────────────────────────────

/// Expire jobs that outlived `job_timeout_minutes`, refunding the chapters that never arrived.
///
/// A job that already delivered chapters keeps them: the refund covers `chapter_count -
/// generated_chapters`, exactly as a partial completion does. The story is auto-submitted when the
/// settings allow it, so a timed-out-but-delivered job is not silently lost.
pub async fn expire_stale_jobs(pool: &MySqlPool, limit: u32) -> Result<i64, ApiError> {
    let settings = ai_repo::settings(pool).await.map_err(ApiError::internal)?;
    let cutoff = chrono::Utc::now().naive_utc()
        - chrono::Duration::minutes(settings.job_timeout_minutes.max(1));
    let jobs = ai_repo::timed_out_jobs(pool, cutoff)
        .await
        .map_err(ApiError::internal)?;
    let mut expired = 0;
    for job in jobs.into_iter().take(limit as usize) {
        let updated = ai_repo::update_job(
            pool,
            &job.id,
            &ai_repo::JobChanges {
                error_detail: Some(Some("Generation timed out".to_owned())),
                ..Default::default()
            },
        )
        .await
        .map_err(ApiError::internal)?;
        let Some(refreshed) = updated else {
            continue;
        };
        finish_short(pool, &refreshed, JOB_EXPIRED).await?;
        expired += 1;
    }
    Ok(expired)
}
