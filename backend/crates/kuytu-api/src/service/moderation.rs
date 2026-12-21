//! Moderation decisions. W4b needs the approval path because publishing a story is what the content
//! tests and the frontend's submit flow depend on; the queue, claims, notes and rejections arrive
//! with the moderation wave (W7).

use kuytu_core::error::ApiError;
use serde_json::json;
use sqlx::MySqlPool;

use crate::dto::chapter::ChapterDto;
use crate::dto::story::StoryDto;
use crate::repo::case as case_repo;
use crate::repo::case::CaseState;
use crate::repo::story as story_repo;
use crate::repo::story::StoryChanges;
use crate::service::story as story_service;
use crate::service::word_count;

/// Approve a pending story and publish its remaining chapters.
///
/// A category or tag retired after the story was submitted is pruned first: publishing is the moment
/// the record becomes a public link, and `/category/<slug>` only resolves active rows, so carrying a
/// retired one would publish a dead link. The guard lives here rather than in the submit path
/// because a moderator cannot reach the taxonomy endpoints to clear it before approving.
pub async fn approve_story(
    pool: &MySqlPool,
    story_id: i64,
    actor_id: Option<i64>,
) -> Result<StoryDto, ApiError> {
    let story = story_service::load(pool, story_id).await?;
    if story.status != "pending_review" {
        return Err(ApiError::validation(
            "Only stories pending review can be approved",
        ));
    }

    let (retired_categories, retired_tags) = story_repo::inactive_records(pool, story_id)
        .await
        .map_err(ApiError::internal)?;
    if !retired_categories.is_empty() || !retired_tags.is_empty() {
        story_repo::prune_records(
            pool,
            story_id,
            &retired_categories
                .iter()
                .map(|(id, _)| *id)
                .collect::<Vec<_>>(),
            &retired_tags.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        )
        .await
        .map_err(ApiError::internal)?;
        crate::repo::audit::create(
            pool,
            actor_id.unwrap_or(0),
            "story_approve_taxonomy_pruned",
            "story",
            story_id,
            &json!({
                "categories": retired_categories.iter().map(|(_, slug)| slug.clone()).collect::<Vec<_>>(),
                "tags": retired_tags.iter().map(|(_, slug)| slug.clone()).collect::<Vec<_>>(),
            }),
        )
        .await
        .map_err(ApiError::internal)?;
    }

    let now = chrono::Utc::now().naive_utc();
    let published = story_repo::update(
        pool,
        story_id,
        &StoryChanges {
            status: Some("published".to_owned()),
            published_at: Some(Some(now)),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Story"))?;
    crate::repo::chapter::publish_by_story(pool, story_id, now)
        .await
        .map_err(ApiError::internal)?;

    // The decision resolves the case; the reviewer is recorded so the audit trail can name them.
    case_repo::set_state(
        pool,
        "story",
        story_id,
        &CaseState {
            ai_status: "human_resolved".to_owned(),
            priority: published.priority.clone(),
            assigned_to_id: published.assigned_to_id,
            resolved_by_id: actor_id,
            resolved_at: Some(now),
            ai_human_agreed: None,
        },
    )
    .await
    .map_err(ApiError::internal)?;

    crate::repo::audit::create(
        pool,
        actor_id.unwrap_or(0),
        "story_approve",
        "story",
        story_id,
        &json!({ "title": published.title }),
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::notification::create(
        pool,
        published.author_id,
        "story_approved",
        Some(story_id),
        None,
        &json!({ "title": published.title }),
    )
    .await
    .map_err(ApiError::internal)?;

    word_count::refresh(pool, story_id).await?;
    story_service::detail(pool, &published).await
}

// ── The review queue ───────────────────────────────────────────────────────

use crate::dto::common::{iso, iso_opt};
use crate::dto::moderation::{
    ContentReportCreate, CopyrightReportCreate, ErrorReportCreate, LatestReviewDto,
    NoteCreateRequest, NoteDto, QueueCountsDto, QueueItemDto, ReportDto, ReportUpdate, SanctionDto,
    SanctionReasonRequest, SuspendRequest,
};
use crate::model::moderation::ReportRow;
use crate::repo::moderation as moderation_repo;
use crate::repo::moderation::{QueueFilters, QueueSort};
use crate::service::settings::SettingsService;
use crate::service::validation;

/// One page of the queue, in the shape the caller asked for.
///
/// `include_counts` selects the page object (`{counts, items, total}`); without it the answer is a
/// plain list, which is what the older client and the tests read.
pub async fn queue(
    pool: &MySqlPool,
    target_type: &str,
    filters: &QueueFilters,
    sort: QueueSort,
    skip: u64,
    limit: u64,
    include_counts: bool,
) -> Result<(Vec<QueueItemDto>, i64, Option<QueueCountsDto>), ApiError> {
    let mut items: Vec<QueueItemDto> = Vec::new();
    let total;

    match target_type {
        "chapter" => {
            let rows = moderation_repo::chapter_queue(pool, filters, sort, skip, limit)
                .await
                .map_err(ApiError::internal)?;
            total = moderation_repo::chapter_queue_total(pool, filters)
                .await
                .map_err(ApiError::internal)?;
            for row in &rows {
                items.push(QueueItemDto {
                    id: row.id,
                    author_id: row.author_id,
                    title: row.title.clone(),
                    description: None,
                    status: row.status.clone(),
                    word_count: row.word_count,
                    category_ids: Vec::new(),
                    submitted_at: iso_opt(row.submitted_at),
                    created_at: iso(row.created_at),
                    author_shadow_banned: row.author_shadow_banned.unwrap_or(false),
                    target_type: "chapter".to_owned(),
                    story_id: Some(row.story_id),
                    chapter_id: Some(row.id),
                    report_id: None,
                    report_kind: None,
                    story_title: row.story_title.clone(),
                    ai_status: row.ai_status.clone(),
                    priority: row.priority.clone(),
                    assigned_to_id: row.assigned_to_id,
                    resolved_by_id: row.resolved_by_id,
                    ai_human_agreed: row.ai_human_agreed,
                    age_hours: age_hours(row.submitted_at.or(Some(row.created_at))),
                    latest_review: latest_review(pool, "chapter", row.id).await?,
                });
            }
        }
        "report" => {
            // The report queue is the three kinds together: a moderator triages one inbox. One
            // query over `kind IN (…)` rather than three loops, which is what makes `skip`,
            // `limit` and `total` mean the same thing here as in the story and chapter queues.
            //
            // The case-state filters are the queue's own: until ADR-112 this branch passed
            // `filters.ai_status` as the **`status`** argument, so `ai_status=needs_human` asked
            // for reports whose lifecycle status was literally `needs_human` — i.e. nothing.
            let report_filters = moderation_repo::ReportFilters {
                ai_status: filters.ai_status.clone(),
                priority: filters.priority.clone(),
                assigned_to: filters.assigned_to,
                unassigned: filters.unassigned,
                ..Default::default()
            };
            let rows = moderation_repo::reports(pool, None, &report_filters, sort, skip, limit)
                .await
                .map_err(ApiError::internal)?;
            total = moderation_repo::reports_total(pool, None, &report_filters)
                .await
                .map_err(ApiError::internal)?;
            for row in &rows {
                items.push(QueueItemDto {
                    id: row.id,
                    author_id: row.reporter_id,
                    title: row
                        .policy_clause
                        .clone()
                        .or_else(|| row.report_type.clone())
                        .unwrap_or_else(|| format!("{} report", row.kind)),
                    description: row.reason.clone().or_else(|| row.description.clone()),
                    status: row.status.clone(),
                    word_count: 0,
                    category_ids: Vec::new(),
                    submitted_at: iso_opt(Some(row.created_at)),
                    created_at: iso(row.created_at),
                    author_shadow_banned: false,
                    target_type: "report".to_owned(),
                    story_id: row.story_id,
                    chapter_id: if row.kind == "error" {
                        Some(row.target_id)
                    } else {
                        None
                    },
                    report_id: Some(row.id),
                    report_kind: Some(row.kind.clone()),
                    story_title: None,
                    ai_status: row.ai_status.clone(),
                    priority: row.priority.clone(),
                    assigned_to_id: row.assigned_to_id,
                    resolved_by_id: row.resolved_by_id,
                    ai_human_agreed: row.ai_human_agreed,
                    age_hours: age_hours(Some(row.created_at)),
                    latest_review: latest_review(pool, "report", row.id).await?,
                });
            }
        }
        _ => {
            let rows = moderation_repo::story_queue(pool, filters, sort, skip, limit)
                .await
                .map_err(ApiError::internal)?;
            total = moderation_repo::story_queue_total(pool, filters)
                .await
                .map_err(ApiError::internal)?;
            for row in &rows {
                items.push(QueueItemDto {
                    id: row.id,
                    author_id: Some(row.author_id),
                    title: row.title.clone(),
                    description: row.description.clone(),
                    status: row.status.clone(),
                    word_count: row.word_count,
                    category_ids: parse_id_list(row.category_ids.as_deref()),
                    submitted_at: iso_opt(row.submitted_at),
                    created_at: iso(row.created_at),
                    author_shadow_banned: row.author_shadow_banned,
                    target_type: "story".to_owned(),
                    story_id: Some(row.id),
                    chapter_id: None,
                    report_id: None,
                    report_kind: None,
                    story_title: None,
                    ai_status: row.ai_status.clone(),
                    priority: row.priority.clone(),
                    assigned_to_id: row.assigned_to_id,
                    resolved_by_id: row.resolved_by_id,
                    ai_human_agreed: row.ai_human_agreed,
                    age_hours: age_hours(row.submitted_at.or(Some(row.created_at))),
                    latest_review: latest_review(pool, "story", row.id).await?,
                });
            }
        }
    }

    let counts = if include_counts {
        Some(counts(pool, target_type).await?)
    } else {
        None
    };
    Ok((items, total, counts))
}

/// The tab counts for one scope.
async fn counts(pool: &MySqlPool, target_type: &str) -> Result<QueueCountsDto, ApiError> {
    let raw = match target_type {
        "chapter" => moderation_repo::chapter_queue_counts(pool).await,
        "report" => moderation_repo::report_queue_counts(pool).await,
        _ => moderation_repo::story_queue_counts(pool).await,
    }
    .map_err(ApiError::internal)?;
    let lookup = |name: &str| {
        raw.iter()
            .filter(|(status, _)| status == name)
            .map(|(_, count)| *count)
            .sum::<i64>()
    };
    Ok(QueueCountsDto {
        needs_human: lookup("needs_human"),
        auto_decided: lookup("auto_approved") + lookup("auto_rejected"),
        errors: lookup("error"),
        unreviewed: lookup("unreviewed"),
        human_resolved: lookup("human_resolved"),
        all: raw.iter().map(|(_, count)| *count).sum(),
    })
}

/// Hours since a timestamp, rounded to one decimal (the queue's age badge).
fn age_hours(stamp: Option<chrono::NaiveDateTime>) -> Option<f64> {
    let stamp = stamp?;
    let seconds = (chrono::Utc::now().naive_utc() - stamp)
        .num_seconds()
        .max(0) as f64;
    Some((seconds / 3600.0 * 10.0).round() / 10.0)
}

/// The latest review of a case, as the queue summarises it.
async fn latest_review(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
) -> Result<Option<LatestReviewDto>, ApiError> {
    Ok(moderation_repo::latest_review(pool, target_type, target_id)
        .await
        .map_err(ApiError::internal)?
        .as_ref()
        .map(LatestReviewDto::from_row))
}

/// `GROUP_CONCAT` gives `"1,2,3"`; a malformed value is ignored rather than failing the page.
fn parse_id_list(raw: Option<&str>) -> Vec<i64> {
    raw.unwrap_or("")
        .split(',')
        .filter_map(|part| part.trim().parse::<i64>().ok())
        .collect()
}

// ── Decisions ──────────────────────────────────────────────────────────────

/// Reject a pending story with a mandatory reason.
pub async fn reject_story(
    pool: &MySqlPool,
    story_id: i64,
    actor_id: Option<i64>,
    reason: &str,
) -> Result<StoryDto, ApiError> {
    let reason = required_reason(reason)?;
    let story = story_service::load(pool, story_id).await?;
    if story.status != "pending_review" {
        return Err(ApiError::validation(
            "Only stories pending review can be rejected",
        ));
    }
    let rejected = story_repo::update(
        pool,
        story_id,
        &StoryChanges {
            status: Some("rejected".to_owned()),
            reject_reason: Some(Some(reason.clone())),
            rejected_at: Some(Some(chrono::Utc::now().naive_utc())),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Story"))?;
    case_repo::set_state(
        pool,
        "story",
        story_id,
        &CaseState {
            ai_status: "human_resolved".to_owned(),
            priority: rejected.priority.clone(),
            assigned_to_id: rejected.assigned_to_id,
            resolved_by_id: actor_id,
            resolved_at: Some(chrono::Utc::now().naive_utc()),
            ai_human_agreed: None,
        },
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id.unwrap_or(0),
        "story_reject",
        "story",
        story_id,
        &json!({ "title": rejected.title, "reason": reason }),
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::notification::create(
        pool,
        rejected.author_id,
        "story_rejected",
        Some(story_id),
        None,
        &json!({ "title": rejected.title, "reason": reason }),
    )
    .await
    .map_err(ApiError::internal)?;
    story_service::detail(pool, &rejected).await
}

/// A moderator takedown of a published story.
pub async fn unpublish_story(
    pool: &MySqlPool,
    story_id: i64,
    actor_id: Option<i64>,
    reason: &str,
) -> Result<StoryDto, ApiError> {
    let reason = required_reason(reason)?;
    let story = story_service::load(pool, story_id).await?;
    if story.status != "published" {
        return Err(ApiError::validation(
            "Only published stories can be unpublished",
        ));
    }
    let unpublished = story_repo::update(
        pool,
        story_id,
        &StoryChanges {
            status: Some("unpublished".to_owned()),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Story"))?;
    crate::repo::audit::create(
        pool,
        actor_id.unwrap_or(0),
        "story_unpublish",
        "story",
        story_id,
        &json!({ "title": unpublished.title, "reason": reason }),
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::notification::create(
        pool,
        unpublished.author_id,
        "story_unpublished",
        Some(story_id),
        None,
        &json!({ "title": unpublished.title, "reason": reason }),
    )
    .await
    .map_err(ApiError::internal)?;
    story_service::detail(pool, &unpublished).await
}

/// A moderator takedown of one live chapter.
pub async fn unpublish_chapter(
    pool: &MySqlPool,
    chapter_id: i64,
    actor_id: Option<i64>,
    reason: &str,
) -> Result<ChapterDto, ApiError> {
    let reason = required_reason(reason)?;
    let chapter = crate::repo::chapter::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    if chapter.status != "published" {
        return Err(ApiError::validation(
            "Only published chapters can be unpublished",
        ));
    }
    let updated = crate::repo::chapter::update(
        pool,
        chapter_id,
        &crate::repo::chapter::ChapterChanges {
            status: Some("unpublished".to_owned()),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Chapter"))?;
    case_repo::set_state(pool, "chapter", chapter_id, &CaseState::fresh())
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id.unwrap_or(0),
        "chapter_unpublish",
        "chapter",
        chapter_id,
        &json!({ "story_id": chapter.story_id, "reason": reason }),
    )
    .await
    .map_err(ApiError::internal)?;
    crate::service::word_count::refresh(pool, chapter.story_id).await?;
    Ok(ChapterDto::from_row(&updated))
}

/// The reason a decision must carry: sanitised, non-empty, at most 2000 characters.
fn required_reason(raw: &str) -> Result<String, ApiError> {
    let cleaned = validation::sanitize_multiline(raw)
        .map_err(|message| ApiError::validation(message).with_field("reason"))?;
    if cleaned.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("reason"),
        );
    }
    if cleaned.chars().count() > 2000 {
        return Err(
            ApiError::validation("String should have at most 2000 characters").with_field("reason"),
        );
    }
    Ok(cleaned)
}

// ── Reports ────────────────────────────────────────────────────────────────

/// The status vocabulary of each kind (ADR-046: the lifecycle differs by kind).
const CONTENT_STATUSES: [&str; 4] = ["open", "reviewing", "resolved", "dismissed"];
const COPYRIGHT_STATUSES: [&str; 4] = ["open", "reviewing", "takedown", "dismissed"];
const ERROR_STATUSES: [&str; 3] = ["open", "fixed", "dismissed"];

/// Submit a content-policy report; the target must exist.
pub async fn create_content_report(
    pool: &MySqlPool,
    settings: &SettingsService,
    reporter_id: i64,
    body: &ContentReportCreate,
) -> Result<ReportDto, ApiError> {
    validate_target(pool, &body.target_type, body.target_id).await?;
    let clause = validation::sanitize_line(&body.policy_clause)
        .map_err(|message| ApiError::validation(message).with_field("policy_clause"))?;
    if clause.is_empty() || clause.chars().count() > 50 {
        return Err(
            ApiError::validation("String should have at most 50 characters")
                .with_field("policy_clause"),
        );
    }
    let reason = required_text(&body.reason, "reason", 5000)?;
    let id = moderation_repo::create_report(
        pool,
        "content",
        Some(reporter_id),
        &body.target_type,
        body.target_id,
        None,
        Some(&clause),
        Some(&reason),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    )
    .await
    .map_err(ApiError::internal)?;
    // The priority comes from the policy clause, which is kind-specific business logic.
    let priority = content_priority(settings, &clause).await?;
    case_repo::set_state(
        pool,
        "report",
        id,
        &CaseState {
            priority,
            ..CaseState::fresh()
        },
    )
    .await
    .map_err(ApiError::internal)?;
    report_by_kind(pool, "content", id).await
}

/// Submit a DMCA/copyright report against a story or a chapter.
///
/// `reporter_id` is `None` when the notice arrives without a session (F-96): a rightsholder who has
/// never signed up must still be able to file one, and the notice itself carries the name, the
/// address and the signature the process needs. Abuse is bounded by the `report` rate-limit bucket
/// on the client IP, not by an account.
pub async fn create_copyright_report(
    pool: &MySqlPool,
    reporter_id: Option<i64>,
    body: &CopyrightReportCreate,
) -> Result<ReportDto, ApiError> {
    if body.target_type != "story" && body.target_type != "chapter" {
        return Err(
            ApiError::validation("String should match pattern '^(story|chapter)$'")
                .with_field("target_type"),
        );
    }
    validate_target(pool, &body.target_type, body.target_id).await?;
    let story_id = if body.target_type == "chapter" {
        crate::repo::chapter::get_by_id(pool, body.target_id)
            .await
            .map_err(ApiError::internal)?
            .map(|row| row.story_id)
    } else {
        Some(body.target_id)
    };
    let full_name = required_text(&body.full_name, "full_name", 255)?;
    let contact_email = required_text(&body.contact_email, "contact_email", 255)?;
    let copyright_work = required_text(&body.copyright_work, "copyright_work", 5000)?;
    let description = required_text(&body.description, "description", 5000)?;
    let good_faith = required_text(&body.good_faith_statement, "good_faith_statement", 5000)?;
    let signature = required_text(&body.signature, "signature", 255)?;

    let id = moderation_repo::create_report(
        pool,
        "copyright",
        reporter_id,
        &body.target_type,
        body.target_id,
        story_id,
        None,
        None,
        Some(&full_name),
        Some(&contact_email),
        Some(&copyright_work),
        Some(&good_faith),
        Some(&signature),
        None,
        Some(&description),
    )
    .await
    .map_err(ApiError::internal)?;
    report_by_kind(pool, "copyright", id).await
}

/// Submit an error/typo report against a chapter.
pub async fn create_error_report(
    pool: &MySqlPool,
    reporter_id: i64,
    body: &ErrorReportCreate,
) -> Result<ReportDto, ApiError> {
    if !["typo", "formatting", "technical"].contains(&body.report_type.as_str()) {
        return Err(ApiError::validation(
            "String should match pattern '^(typo|formatting|technical)$'",
        )
        .with_field("report_type"));
    }
    let chapter = crate::repo::chapter::get_by_id(pool, body.chapter_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none() && row.story_id == body.story_id)
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    let description = required_text(&body.description, "description", 5000)?;
    let id = moderation_repo::create_report(
        pool,
        "error",
        Some(reporter_id),
        "chapter",
        body.chapter_id,
        Some(chapter.story_id),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        Some(&body.report_type),
        Some(&description),
    )
    .await
    .map_err(ApiError::internal)?;
    report_by_kind(pool, "error", id).await
}

/// One page of reports of one kind.
/// The `ai_status` vocabulary the triage lists accept (ADR-112).
///
/// `all` is a **selector**, not a state: it clears the filter, which is what the queue's "every
/// case" tab sends. `auto_decided` is not a stored state either — it is the tab that summarises
/// `auto_approved` and `auto_rejected`, exactly as `QueueCountsDto::auto_decided` counts them.
pub const AI_STATUSES: [&str; 8] = [
    "all",
    "unreviewed",
    "auto_approved",
    "auto_rejected",
    "auto_decided",
    "needs_human",
    "error",
    "human_resolved",
];

/// The priorities `ck_cases_priority` allows.
pub const PRIORITIES: [&str; 2] = ["normal", "high"];

/// The triage orders, oldest first by default so nothing starves.
pub const QUEUE_SORTS: [&str; 3] = ["oldest", "newest", "priority"];

/// The documented-pattern refusal: the sentence a `422` names the field with.
pub fn pattern_error(pattern: &str, field: &str) -> ApiError {
    ApiError::validation(format!("String should match pattern '{pattern}'")).with_field(field)
}

/// Resolve the `assigned_to` selector against the caller.
///
/// Shared by the queue and the three triage lists: `me`/`self` means the signed-in moderator
/// (a service key has no user id, so it is refused), `unassigned` is a null assignee, `all` clears
/// the filter, and anything numeric is a user id.
pub fn assigned_selector(
    raw: Option<&str>,
    actor_user_id: Option<i64>,
) -> Result<(Option<i64>, bool), ApiError> {
    match raw {
        None => Ok((None, false)),
        Some("me") | Some("self") => Ok((
            Some(
                actor_user_id
                    .ok_or_else(|| ApiError::validation("'me' needs a human moderator"))?,
            ),
            false,
        )),
        Some("unassigned") => Ok((None, true)),
        Some("all") | Some("") => Ok((None, false)),
        Some(value) => value
            .parse::<i64>()
            .map(|id| (Some(id), false))
            .map_err(|_| pattern_error("^(me|self|unassigned|\\d+)$", "assigned_to")),
    }
}

/// The typed input of one queue request, before validation.
#[derive(Debug, Default)]
pub struct QueueInput<'a> {
    pub target_type: Option<&'a str>,
    pub ai_status: Option<&'a str>,
    pub priority: Option<&'a str>,
    pub assigned_to: Option<&'a str>,
    pub sort: Option<&'a str>,
}

/// A validated queue request: the scope, the filters and the order (ADR-112).
pub struct QueueRequest {
    pub target_type: &'static str,
    pub filters: QueueFilters,
    pub sort: QueueSort,
}

/// Validate one queue request and turn it into what the repository binds.
///
/// The queue's default is `story` + `oldest` (oldest first so nothing starves), and its
/// `ai_status` vocabulary is the same seven values the triage lists accept — including
/// `auto_decided`, which the contract has always declared and this handler used to refuse with a
/// `422` (ADR-112).
pub fn queue_request(
    input: &QueueInput<'_>,
    actor_user_id: Option<i64>,
) -> Result<QueueRequest, ApiError> {
    let target_type = match input.target_type.unwrap_or("story") {
        "story" => "story",
        "chapter" => "chapter",
        "report" => "report",
        "all" => "all",
        _ => return Err(pattern_error("^(story|chapter|report|all)$", "target_type")),
    };
    if let Some(ai_status) = input.ai_status
        && !AI_STATUSES.contains(&ai_status)
    {
        return Err(pattern_error(
            "^(all|unreviewed|auto_approved|auto_rejected|auto_decided|needs_human|error|human_resolved)$",
            "ai_status",
        ));
    }
    if let Some(priority) = input.priority
        && !PRIORITIES.contains(&priority)
    {
        return Err(pattern_error("^(normal|high)$", "priority"));
    }
    let sort = input.sort.unwrap_or("oldest");
    if !QUEUE_SORTS.contains(&sort) {
        return Err(pattern_error("^(oldest|newest|priority)$", "sort"));
    }
    let (assigned_to, unassigned) = assigned_selector(input.assigned_to, actor_user_id)?;

    Ok(QueueRequest {
        target_type,
        filters: QueueFilters {
            ai_status: input.ai_status.map(str::to_owned),
            priority: input.priority.map(str::to_owned),
            assigned_to,
            unassigned,
        },
        sort: QueueSort::parse(Some(sort)),
    })
}

/// The typed input of one triage list, before validation.
#[derive(Debug, Default)]
pub struct ReportListInput<'a> {
    pub status: Option<&'a str>,
    pub target_type: Option<&'a str>,
    pub chapter_id: Option<i64>,
    pub ai_status: Option<&'a str>,
    pub priority: Option<&'a str>,
    pub assigned_to: Option<&'a str>,
    pub sort: Option<&'a str>,
}

/// Validate one triage list and turn it into what the repository binds.
///
/// `sort` defaults to `newest` here (the contract says so for `/reports/*`) while the queue defaults
/// to `oldest`; the two callers pass their own default through [`ReportListInput::sort`]. Every
/// closed vocabulary is checked, because a typo that answers an empty page reads as "nothing to do"
/// — the same failure ADR-111 fixed for `payment_flag`.
pub fn report_filters(
    input: &ReportListInput<'_>,
    actor_user_id: Option<i64>,
) -> Result<(moderation_repo::ReportFilters, QueueSort), ApiError> {
    if let Some(ai_status) = input.ai_status
        && !AI_STATUSES.contains(&ai_status)
    {
        return Err(pattern_error(
            "^(all|unreviewed|auto_approved|auto_rejected|auto_decided|needs_human|error|human_resolved)$",
            "ai_status",
        ));
    }
    if let Some(priority) = input.priority
        && !PRIORITIES.contains(&priority)
    {
        return Err(pattern_error("^(normal|high)$", "priority"));
    }
    let sort = input.sort.unwrap_or("newest");
    if !QUEUE_SORTS.contains(&sort) {
        return Err(pattern_error("^(oldest|newest|priority)$", "sort"));
    }
    let (assigned_to, unassigned) = assigned_selector(input.assigned_to, actor_user_id)?;

    Ok((
        moderation_repo::ReportFilters {
            status: input.status.map(str::to_owned),
            target_type: input.target_type.map(str::to_owned),
            chapter_id: input.chapter_id,
            ai_status: input.ai_status.map(str::to_owned),
            priority: input.priority.map(str::to_owned),
            assigned_to,
            unassigned,
        },
        QueueSort::parse(Some(sort)),
    ))
}

/// One page of reports of one kind, with every documented filter applied (ADR-112).
/// One page of reports of one kind, and how many the same filters match (ADR-114).
///
/// The total is a second `COUNT(*)` over the identical `WHERE` — the same helper the queue uses —
/// because the page alone cannot tell "the last page" from "the first of several".
pub async fn list_reports(
    pool: &MySqlPool,
    kind: &str,
    input: &ReportListInput<'_>,
    actor_user_id: Option<i64>,
    skip: u64,
    limit: u64,
) -> Result<(Vec<ReportDto>, i64), ApiError> {
    if let Some(status) = input.status {
        validate_status(kind, status)?;
    }
    let (filters, sort) = report_filters(input, actor_user_id)?;
    let rows = moderation_repo::reports(pool, Some(kind), &filters, sort, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = moderation_repo::reports_total(pool, Some(kind), &filters)
        .await
        .map_err(ApiError::internal)?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        let mut dto = ReportDto::from_row(row);
        // The queue badge reads the newest review; one query per row is fine at page size.
        dto.latest_review = moderation_repo::latest_review(pool, "report", row.id)
            .await
            .map_err(ApiError::internal)?
            .as_ref()
            .map(crate::dto::moderation::LatestReviewDto::from_row);
        items.push(dto);
    }
    Ok((items, total))
}

/// One report of one kind.
pub async fn get_report(pool: &MySqlPool, kind: &str, id: i64) -> Result<ReportDto, ApiError> {
    report_by_kind(pool, kind, id).await
}

/// Advance a report's lifecycle and/or triage state.
///
/// Closing a report (`resolved`/`dismissed`/`fixed`/`takedown`) needs a resolution note: a closed
/// row with no explanation is useless to the next moderator. A copyright `takedown` unpublishes the
/// target, because that is what the decision means.
pub async fn update_report(
    pool: &MySqlPool,
    kind: &str,
    id: i64,
    actor_id: i64,
    body: &ReportUpdate,
) -> Result<ReportDto, ApiError> {
    let existing = moderation_repo::report(pool, kind, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found(report_entity(kind)))?;

    let status = body.status.as_deref();
    if let Some(status) = status {
        validate_status(kind, status)?;
    }
    let terminal = matches!(status, Some(value) if is_terminal(kind, value));
    // Content and copyright close only with an explanation; an error report is a chore, not a
    // decision, so `fixed` needs none (the Python workflow draws the same line).
    if terminal && kind != "error" {
        let note = body
            .resolution_note
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if note.is_none() {
            return Err(
                ApiError::validation("A resolution note is required to close a report")
                    .with_field("resolution_note"),
            );
        }
    }

    let note = match body.resolution_note.as_deref() {
        Some(value) => Some(required_text(value, "resolution_note", 5000)?),
        None => None,
    };
    moderation_repo::update_report(pool, id, status, note.as_deref())
        .await
        .map_err(ApiError::internal)?;

    // The triage half lives in the case row, and `handled_by_id` is read back from it, so the
    // resolution is written whether or not the caller also touched the triage fields.
    case_repo::set_state(
        pool,
        "report",
        id,
        &CaseState {
            ai_status: body
                .ai_status
                .clone()
                .unwrap_or_else(|| existing.ai_status.clone()),
            priority: body
                .priority
                .clone()
                .unwrap_or_else(|| existing.priority.clone()),
            assigned_to_id: body.assigned_to_id.or(existing.assigned_to_id),
            resolved_by_id: if kind == "error" && !terminal {
                existing.resolved_by_id
            } else {
                Some(actor_id)
            },
            resolved_at: if terminal {
                Some(chrono::Utc::now().naive_utc())
            } else {
                None
            },
            ai_human_agreed: existing.ai_human_agreed,
        },
    )
    .await
    .map_err(ApiError::internal)?;

    if status == Some("takedown") {
        takedown(
            pool,
            actor_id,
            &existing,
            note.as_deref().unwrap_or("Copyright takedown"),
        )
        .await?;
    }

    crate::repo::audit::create(
        pool,
        actor_id,
        "report_update",
        &format!("report_{kind}"),
        id,
        &json!({ "from": existing.status, "to": status }),
    )
    .await
    .map_err(ApiError::internal)?;
    report_by_kind(pool, kind, id).await
}

/// Whether a status closes a report of this kind.
fn is_terminal(kind: &str, status: &str) -> bool {
    match kind {
        "copyright" => matches!(status, "takedown" | "dismissed"),
        "error" => matches!(status, "fixed" | "dismissed"),
        _ => matches!(status, "resolved" | "dismissed"),
    }
}

/// Unpublish what a copyright takedown names.
async fn takedown(
    pool: &MySqlPool,
    actor_id: i64,
    report: &ReportRow,
    reason: &str,
) -> Result<(), ApiError> {
    match report.target_type.as_str() {
        "chapter" => {
            let chapter = crate::repo::chapter::get_by_id(pool, report.target_id)
                .await
                .map_err(ApiError::internal)?;
            if let Some(chapter) = chapter.filter(|row| row.status == "published") {
                unpublish_chapter(pool, chapter.id, Some(actor_id), reason).await?;
            }
            Ok(())
        }
        _ => {
            let story = crate::repo::story::get_by_id(pool, report.target_id)
                .await
                .map_err(ApiError::internal)?;
            if let Some(story) = story.filter(|row| row.status == "published") {
                unpublish_story(pool, story.id, Some(actor_id), reason).await?;
            }
            Ok(())
        }
    }
}

/// Read one report of a kind, naming the entity in the 404.
async fn report_by_kind(pool: &MySqlPool, kind: &str, id: i64) -> Result<ReportDto, ApiError> {
    let row = moderation_repo::report(pool, kind, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found(report_entity(kind)))?;
    Ok(ReportDto::from_row(&row))
}

/// The sentence a missing report answers with.
fn report_entity(kind: &str) -> &'static str {
    match kind {
        "copyright" => "Copyright report",
        "error" => "Error report",
        _ => "Content report",
    }
}

/// The statuses a kind allows; an unknown one is a 422 naming `status`.
fn validate_status(kind: &str, status: &str) -> Result<(), ApiError> {
    let allowed: &[&str] = match kind {
        "copyright" => &COPYRIGHT_STATUSES,
        "error" => &ERROR_STATUSES,
        _ => &CONTENT_STATUSES,
    };
    if !allowed.contains(&status) {
        return Err(ApiError::validation(format!(
            "Input should be one of: {}",
            allowed.join(", ")
        ))
        .with_field("status"));
    }
    Ok(())
}

/// The report target must exist; a missing one is the documented 404.
async fn validate_target(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
) -> Result<(), ApiError> {
    match target_type {
        "story" => story_service::load(pool, target_id).await.map(|_| ()),
        "chapter" => crate::repo::chapter::get_by_id(pool, target_id)
            .await
            .map_err(ApiError::internal)?
            .filter(|row| row.deleted_at.is_none())
            .map(|_| ())
            .ok_or_else(|| ApiError::not_found("Chapter")),
        "comment" => crate::repo::social::comment_by_id(pool, target_id)
            .await
            .map_err(ApiError::internal)?
            .map(|_| ())
            .ok_or_else(|| ApiError::not_found("Comment")),
        "user" => crate::service::user::ensure_exists(pool, target_id)
            .await
            .map(|_| ()),
        _ => Err(ApiError::validation(
            "String should match pattern '^(story|chapter|comment|user)$'",
        )
        .with_field("target_type")),
    }
}

/// A sanitised, non-empty text field with a ceiling.
fn required_text(raw: &str, field: &str, max: usize) -> Result<String, ApiError> {
    let cleaned = validation::sanitize_multiline(raw)
        .map_err(|message| ApiError::validation(message).with_field(field))?;
    if cleaned.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field(field),
        );
    }
    if cleaned.chars().count() > max {
        return Err(
            ApiError::validation(format!("String should have at most {max} characters"))
                .with_field(field),
        );
    }
    Ok(cleaned)
}

/// A policy clause in the configured high-priority list raises the case priority.
pub async fn content_priority(
    settings: &SettingsService,
    clause: &str,
) -> Result<String, ApiError> {
    // The clause vocabulary is the automation's "forced human" list, lower-cased.
    let high = settings.get_str("AUTOMATION_FORCED_HUMAN_CODES");
    let clause = clause.trim().to_lowercase();
    Ok(
        if !clause.is_empty() && high.split(',').any(|item| item.trim() == clause) {
            "high".to_owned()
        } else {
            "normal".to_owned()
        },
    )
}

// ── Notes ──────────────────────────────────────────────────────────────────

/// Add a note (or a sanction proposal) to a case.
pub async fn add_note(
    pool: &MySqlPool,
    actor_id: i64,
    body: &NoteCreateRequest,
) -> Result<NoteDto, ApiError> {
    if !["story", "chapter", "report"].contains(&body.target_type.as_str()) {
        return Err(
            ApiError::validation("String should match pattern '^(story|chapter|report)$'")
                .with_field("target_type"),
        );
    }
    if !["note", "proposal"].contains(&body.kind.as_str()) {
        return Err(
            ApiError::validation("String should match pattern '^(note|proposal)$'")
                .with_field("kind"),
        );
    }
    let text = required_text(&body.body, "body", 2000)?;
    let row = moderation_repo::create_note(
        pool,
        &body.target_type,
        body.target_id,
        body.report_kind.as_deref(),
        &body.kind,
        &text,
        Some(actor_id),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(NoteDto::from_row(&row))
}

/// One page of notes, optionally narrowed to a case.
pub async fn list_notes(
    pool: &MySqlPool,
    target_type: Option<&str>,
    target_id: Option<i64>,
    skip: u64,
    limit: u64,
) -> Result<Vec<NoteDto>, ApiError> {
    let Some(target_type) = target_type else {
        return Ok(Vec::new());
    };
    let Some(target_id) = target_id else {
        return Ok(Vec::new());
    };
    let rows = moderation_repo::notes_for(pool, target_type, target_id, None, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows.iter().map(NoteDto::from_row).collect())
}

// ── Sanctions ──────────────────────────────────────────────────────────────

/// Role levels, highest wins: a moderator may never sanction a peer or a superior.
fn role_level(role: &str) -> u8 {
    match role {
        "admin" => 3,
        "moderator" => 2,
        "author" => 1,
        _ => 0,
    }
}

/// Read the target and refuse the sanction when it is yourself or a peer.
async fn sanction_target(
    pool: &MySqlPool,
    actor_id: i64,
    user_id: i64,
) -> Result<crate::model::user::UserRow, ApiError> {
    let target = crate::service::user::ensure_exists(pool, user_id).await?;
    if target.id == actor_id {
        return Err(ApiError::forbidden("You cannot sanction yourself"));
    }
    let actor = crate::service::user::ensure_exists(pool, actor_id).await?;
    if role_level(&target.role) >= role_level(&actor.role) {
        return Err(ApiError::forbidden(
            "You cannot sanction a user at or above your role",
        ));
    }
    Ok(target)
}

/// Ban an account permanently: it is deactivated and every session is revoked.
///
/// The revocation is not decoration. A sanction that only wrote the row left the account refreshing
/// a token every 15 minutes and writing with the old one for the whole refresh lifetime (B-89), so
/// the ban and the sign-out happen in the same request. `shadow_ban_user` deliberately does *not*
/// do this: it must stay invisible to the account it is applied to.
pub async fn ban_user(
    pool: &MySqlPool,
    redis: &mut redis::aio::ConnectionManager,
    actor_id: i64,
    user_id: i64,
    reason: &str,
) -> Result<SanctionDto, ApiError> {
    let reason = required_reason(reason)?;
    sanction_target(pool, actor_id, user_id).await?;
    let now = chrono::Utc::now().naive_utc();
    crate::repo::user::apply_sanction(
        pool,
        user_id,
        &crate::repo::user::Sanction {
            banned_at: Some(Some(now)),
            ban_reason: Some(Some(reason.clone())),
            banned_by_id: Some(Some(actor_id)),
            suspended_until: Some(None),
            is_active: Some(false),
            is_shadow_banned: None,
        },
    )
    .await
    .map_err(ApiError::internal)?;
    // Every refresh token the account holds, so a session opened before the ban cannot be renewed.
    crate::service::auth::logout_all(redis, user_id).await?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "user_ban",
        "user",
        user_id,
        &json!({ "reason": reason }),
    )
    .await
    .map_err(ApiError::internal)?;
    sanction_response(pool, user_id, "ban").await
}

/// Lift a ban and reactivate the account.
pub async fn unban_user(
    pool: &MySqlPool,
    actor_id: i64,
    user_id: i64,
) -> Result<SanctionDto, ApiError> {
    crate::service::user::ensure_exists(pool, user_id).await?;
    crate::repo::user::apply_sanction(
        pool,
        user_id,
        &crate::repo::user::Sanction {
            banned_at: Some(None),
            ban_reason: Some(None),
            suspended_until: Some(None),
            is_active: Some(true),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::audit::create(pool, actor_id, "user_unban", "user", user_id, &json!({}))
        .await
        .map_err(ApiError::internal)?;
    sanction_response(pool, user_id, "unban").await
}

/// Suspend an account until a moment in the future.
///
/// Like [`ban_user`], the sessions end with the sanction: a suspension that only wrote a timestamp
/// would be a 15-minute speed bump, because the account would refresh its way past it.
pub async fn suspend_user(
    pool: &MySqlPool,
    redis: &mut redis::aio::ConnectionManager,
    actor_id: i64,
    user_id: i64,
    body: &SuspendRequest,
) -> Result<SanctionDto, ApiError> {
    let reason = required_reason(&body.reason)?;
    sanction_target(pool, actor_id, user_id).await?;
    let until = parse_timestamp(&body.until).ok_or_else(|| {
        ApiError::validation(
            "Input should be a valid datetime, invalid datetime separator, expected `T`, `t` or ` `",
        )
        .with_field("until")
    })?;
    if until <= chrono::Utc::now().naive_utc() {
        return Err(
            ApiError::validation("Suspension expiry must be in the future").with_field("until"),
        );
    }
    crate::repo::user::apply_sanction(
        pool,
        user_id,
        &crate::repo::user::Sanction {
            suspended_until: Some(Some(until)),
            ban_reason: Some(Some(reason.clone())),
            banned_by_id: Some(Some(actor_id)),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?;
    crate::service::auth::logout_all(redis, user_id).await?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "user_suspend",
        "user",
        user_id,
        &json!({ "reason": reason, "until": until.to_string() }),
    )
    .await
    .map_err(ApiError::internal)?;
    sanction_response(pool, user_id, "suspend").await
}

/// Toggle the silent shadow-ban flag.
pub async fn shadow_ban_user(
    pool: &MySqlPool,
    actor_id: i64,
    user_id: i64,
    body: &SanctionReasonRequest,
) -> Result<SanctionDto, ApiError> {
    let reason = required_reason(body.reason.as_deref().unwrap_or(""))?;
    sanction_target(pool, actor_id, user_id).await?;
    crate::repo::user::apply_sanction(
        pool,
        user_id,
        &crate::repo::user::Sanction {
            is_shadow_banned: Some(body.enabled),
            ban_reason: if body.enabled {
                Some(Some(reason.clone()))
            } else {
                None
            },
            banned_by_id: if body.enabled {
                Some(Some(actor_id))
            } else {
                None
            },
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?;
    let action = if body.enabled {
        "user_shadow_ban"
    } else {
        "user_shadow_unban"
    };
    crate::repo::audit::create(
        pool,
        actor_id,
        action,
        "user",
        user_id,
        &json!({ "reason": reason, "enabled": body.enabled }),
    )
    .await
    .map_err(ApiError::internal)?;
    sanction_response(
        pool,
        user_id,
        if body.enabled {
            "shadow_ban"
        } else {
            "shadow_unban"
        },
    )
    .await
}

/// The sanction answer for one account.
async fn sanction_response(
    pool: &MySqlPool,
    user_id: i64,
    action: &str,
) -> Result<SanctionDto, ApiError> {
    let user = crate::service::user::ensure_exists(pool, user_id).await?;
    Ok(SanctionDto {
        user_id,
        action: action.to_owned(),
        is_active: user.is_active,
        is_shadow_banned: user.is_shadow_banned,
        suspended_until: user.suspended_until.map(|value| value.to_string()),
        banned_at: user.banned_at.map(|value| value.to_string()),
        ban_reason: user.ban_reason.clone(),
    })
}

/// Parse an ISO-8601 timestamp; `None` when the client sent something else.
fn parse_timestamp(raw: &str) -> Option<chrono::NaiveDateTime> {
    let mut trimmed = raw.trim();
    // Strip a trailing UTC offset (`+00:00`, `-05:00`) or `Z`; the API stores naive UTC.
    if trimmed.ends_with('Z') {
        trimmed = &trimmed[..trimmed.len() - 1];
    } else if let Some(index) = trimmed.rfind(['+', '-'])
        && index > 10
    {
        trimmed = &trimmed[..index];
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(value) = chrono::NaiveDateTime::parse_from_str(trimmed, format) {
            return Some(value);
        }
    }
    None
}

// ── Chapter decisions and case assignments ─────────────────────────────────

/// Publish one pending chapter.
pub async fn approve_chapter(
    pool: &MySqlPool,
    chapter_id: i64,
    actor_id: Option<i64>,
) -> Result<ChapterDto, ApiError> {
    let chapter = crate::repo::chapter::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    if chapter.status != "pending_review" {
        return Err(ApiError::validation(
            "Only chapters pending review can be approved",
        ));
    }
    let now = chrono::Utc::now().naive_utc();
    let approved = crate::repo::chapter::update(
        pool,
        chapter_id,
        &crate::repo::chapter::ChapterChanges {
            status: Some("published".to_owned()),
            published_at: Some(Some(now)),
            reject_reason: Some(None),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Chapter"))?;
    resolve_case(pool, "chapter", chapter_id, actor_id).await?;
    crate::repo::audit::create(
        pool,
        actor_id.unwrap_or(0),
        "chapter_approve",
        "chapter",
        chapter_id,
        &json!({ "story_id": chapter.story_id, "title": chapter.title }),
    )
    .await
    .map_err(ApiError::internal)?;
    crate::service::word_count::refresh(pool, chapter.story_id).await?;
    Ok(ChapterDto::from_row(&approved))
}

/// Reject one pending chapter with a reason the author reads.
pub async fn reject_chapter(
    pool: &MySqlPool,
    chapter_id: i64,
    actor_id: Option<i64>,
    reason: &str,
) -> Result<ChapterDto, ApiError> {
    let reason = required_reason(reason)?;
    let chapter = crate::repo::chapter::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    if chapter.status != "pending_review" {
        return Err(ApiError::validation(
            "Only chapters pending review can be rejected",
        ));
    }
    let rejected = crate::repo::chapter::update(
        pool,
        chapter_id,
        &crate::repo::chapter::ChapterChanges {
            status: Some("rejected".to_owned()),
            reject_reason: Some(Some(reason.clone())),
            rejected_at: Some(Some(chrono::Utc::now().naive_utc())),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Chapter"))?;
    resolve_case(pool, "chapter", chapter_id, actor_id).await?;
    crate::repo::audit::create(
        pool,
        actor_id.unwrap_or(0),
        "chapter_reject",
        "chapter",
        chapter_id,
        &json!({ "title": chapter.title, "reason": reason }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(ChapterDto::from_row(&rejected))
}

/// Claim a case: the reviewer takes it out of the shared pool.
pub async fn claim(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    actor_id: i64,
) -> Result<CaseState, ApiError> {
    let current = crate::repo::case::load(pool, target_type, target_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    if current.assigned_to_id.is_some() && current.assigned_to_id != Some(actor_id) {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "CASE_ALREADY_CLAIMED",
            "This case is already claimed by another reviewer",
        ));
    }
    let mut next = current;
    next.assigned_to_id = Some(actor_id);
    case_repo::set_state(pool, target_type, target_id, &next)
        .await
        .map_err(ApiError::internal)?;
    Ok(next)
}

/// Release a case back to the pool.
pub async fn release(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    actor_id: i64,
) -> Result<CaseState, ApiError> {
    let mut current = crate::repo::case::load(pool, target_type, target_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    if let Some(assignee) = current.assigned_to_id
        && assignee != actor_id
    {
        return Err(ApiError::forbidden(
            "Only the reviewer holding this case can release it",
        ));
    }
    current.assigned_to_id = None;
    case_repo::set_state(pool, target_type, target_id, &current)
        .await
        .map_err(ApiError::internal)?;
    Ok(current)
}

/// Reopen a decided case: the decision is undone and the case is reviewable again.
pub async fn reopen(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    actor_id: i64,
    reason: &str,
) -> Result<CaseState, ApiError> {
    let reason = required_reason(reason)?;
    case_repo::set_state(pool, target_type, target_id, &CaseState::fresh())
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        &format!("{target_type}_reopen"),
        target_type,
        target_id,
        &json!({ "reason": reason }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(CaseState::fresh())
}

/// Mark a case as decided by this reviewer.
async fn resolve_case(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    actor_id: Option<i64>,
) -> Result<(), ApiError> {
    let current = crate::repo::case::load(pool, target_type, target_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    case_repo::set_state(
        pool,
        target_type,
        target_id,
        &CaseState {
            ai_status: "human_resolved".to_owned(),
            resolved_by_id: actor_id,
            resolved_at: Some(chrono::Utc::now().naive_utc()),
            ..current
        },
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(())
}

// ── Admin user directory ───────────────────────────────────────────────────

/// The sort columns the directory accepts; anything else is a 422 naming `sort`.
const DIRECTORY_SORTS: [&str; 6] = ["id", "username", "email", "role", "created_at", "is_active"];

/// One page of the directory plus the unfiltered total.
pub async fn list_users(
    pool: &MySqlPool,
    filters: &crate::repo::user::DirectoryFilters,
    sort: Option<&str>,
    order: Option<&str>,
    skip: u64,
    limit: u64,
) -> Result<(Vec<crate::dto::user::UserAdminDto>, i64), ApiError> {
    let sort = sort.unwrap_or("id");
    if !DIRECTORY_SORTS.contains(&sort) {
        return Err(ApiError::validation(
            "String should match pattern '^(id|username|email|role|created_at|is_active)$'",
        )
        .with_field("sort"));
    }
    let descending = match order {
        None => true,
        Some("asc") => false,
        Some("desc") => true,
        Some(_) => {
            return Err(
                ApiError::validation("String should match pattern '^(asc|desc)$'")
                    .with_field("order"),
            );
        }
    };
    let rows = crate::repo::user::directory(pool, filters, sort, descending, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = crate::repo::user::directory_total(pool, filters)
        .await
        .map_err(ApiError::internal)?;
    Ok((
        rows.iter()
            .map(crate::dto::user::UserAdminDto::from_row)
            .collect(),
        total,
    ))
}

/// One account as the admin directory shows it.
pub async fn admin_user(
    pool: &MySqlPool,
    user_id: i64,
) -> Result<crate::dto::user::UserAdminDto, ApiError> {
    let row = crate::repo::user::get_by_id(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("User"))?;
    Ok(crate::dto::user::UserAdminDto::from_row(&row))
}
