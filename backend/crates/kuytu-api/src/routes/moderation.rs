//! `/api/v1/moderation/*` — the decision surface: the queue, its case bundles, story and chapter
//! decisions, assignments, notes, reviews and the three report inboxes.
//!
//! Every handler accepts a human moderator/admin **or** a scope-holding service key through
//! [`Actor`]. The three actions reserved for people (claim, release, reopen) say so.

use axum::Json;
use axum::extract::{Query, State};
use kuytu_core::error::ApiError;
use serde::Deserialize;

use crate::dto::chapter::ChapterDto;
use crate::dto::common::ErrorEnvelope;
use crate::dto::moderation::{
    ContentReportCreate, CopyrightReportCreate, ErrorReportCreate, NoteCreateRequest,
    QueueCountsDto, QueueItemDto, QueuePageDto, QueueResponseDto, ReasonRequest, ReportDto,
    ReportUpdate,
};
use crate::dto::review::{
    AssignResponse, ChapterContextDto, DecisionRequest, NoteDto, ReportCaseDto,
    ReviewCreateRequest, ReviewDto, StoryContextDto,
};
use crate::dto::story::StoryDto;
use crate::extract::actor::Actor;
use crate::extract::optional_user::OptionalUser;
use crate::extract::settings::Settings;
use crate::extract::verified::VerifiedUser;
use crate::repo::moderation::QueueSort;
use crate::routes::{App, Body, IdParam};
use crate::service::moderation as moderation_service;
use crate::service::pagination::{Pagination, RawPagination};
use crate::service::review as review_service;

/// The queue query string.
#[derive(Debug, Default, Deserialize)]
pub struct QueueQuery {
    /// `story` (default), `chapter`, `report` or `all`.
    pub target_type: Option<String>,
    /// `unreviewed` | `needs_human` | `auto_approved` | … or `all`.
    pub ai_status: Option<String>,
    pub priority: Option<String>,
    /// `me` | `self` | `unassigned` | a user id.
    pub assigned_to: Option<String>,
    /// `oldest` (default), `newest` or `priority`.
    pub sort: Option<String>,
    pub include_counts: Option<String>,
    pub skip: Option<String>,
    pub limit: Option<String>,
}

/// Whether a query flag is on (`true`/`1`/`yes`).
fn flag(raw: Option<&str>) -> bool {
    matches!(
        raw.map(str::to_ascii_lowercase).as_deref(),
        Some("true" | "1" | "yes")
    )
}

/// `GET /api/v1/moderation/queue` — the review queue.
///
/// Without `include_counts` the body is a plain list (the older client); with it the body is
/// `{counts, items, total}` so a tab badge needs no second request.
#[utoipa::path(
    get,
    path = "/api/v1/moderation/queue",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("target_type" = Option<String>, Query, description = "Target type"),
        ("ai_status" = Option<String>, Query, description = "Ai status"),
        ("priority" = Option<String>, Query, description = "Priority"),
        ("assigned_to" = Option<String>, Query, description = "Assigned to"),
        ("sort" = Option<String>, Query, description = "Sort"),
        ("include_counts" = Option<bool>, Query, description = "Include counts"),
        ("skip" = Option<i64>, Query, description = "Skip"),
        ("limit" = Option<i64>, Query, description = "Limit"),
    ),
    responses(
        (status = 200, description = "The queue", body = QueueResponseDto),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 422, description = "An invalid filter", body = ErrorEnvelope),
    )
)]
pub async fn list_queue(
    State(state): App,
    Query(query): Query<QueueQuery>,
    actor: Actor,
    Settings(settings): Settings,
) -> Result<Json<QueueResponseDto>, ApiError> {
    actor.require_scope("moderation:read")?;
    let page = Pagination::from_query(
        &RawPagination {
            skip: query.skip.clone(),
            limit: query.limit.clone(),
        },
        &settings,
        Some(20),
    )?;

    let request = moderation_service::queue_request(
        &moderation_service::QueueInput {
            target_type: query.target_type.as_deref(),
            ai_status: query.ai_status.as_deref(),
            priority: query.priority.as_deref(),
            assigned_to: query.assigned_to.as_deref(),
            sort: query.sort.as_deref(),
        },
        actor.user_id,
    )?;
    let target_type = request.target_type;
    let filters = request.filters;
    let sort = request.sort;
    let include_counts = flag(query.include_counts.as_deref());

    let kinds: Vec<&str> = if target_type == "all" {
        vec!["story", "chapter", "report"]
    } else {
        vec![target_type]
    };

    let mut items: Vec<QueueItemDto> = Vec::new();
    let mut total = 0i64;
    let mut counts = QueueCountsDto::default();
    for kind in &kinds {
        // `all` asks each queue for the whole first slice, then merges: a single SQL union across
        // three different tables would repeat every filter in a fourth place.
        let kind_skip = if target_type == "all" { 0 } else { page.skip };
        let kind_limit = if target_type == "all" {
            page.skip + page.limit
        } else {
            page.limit
        };
        let (kind_items, kind_total, kind_counts) = moderation_service::queue(
            &state.db,
            kind,
            &filters,
            sort,
            kind_skip,
            kind_limit,
            include_counts,
        )
        .await?;
        items.extend(kind_items);
        total += kind_total;
        if let Some(part) = kind_counts {
            counts.needs_human += part.needs_human;
            counts.auto_decided += part.auto_decided;
            counts.errors += part.errors;
            counts.unreviewed += part.unreviewed;
            counts.human_resolved += part.human_resolved;
            counts.all += part.all;
        }
    }

    if target_type == "all" {
        // High priority first, then the queue's own time order.
        items.sort_by(|left, right| {
            let key = |item: &QueueItemDto| (item.priority == "high", item.created_at.clone());
            let ordering = key(left).cmp(&key(right));
            if sort == QueueSort::Newest {
                ordering.reverse()
            } else {
                ordering
            }
        });
        let start = page.skip as usize;
        let end = (start + page.limit as usize).min(items.len());
        items = if start < items.len() {
            items[start..end].to_vec()
        } else {
            Vec::new()
        };
    }

    Ok(Json(if include_counts {
        QueueResponseDto::Page(QueuePageDto {
            counts,
            items,
            total,
        })
    } else {
        QueueResponseDto::Items(items)
    }))
}

/// `GET /api/v1/moderation/queue/{story_id}/context` — everything a reviewer reads in one call.
#[utoipa::path(
    get,
    path = "/api/v1/moderation/queue/{story_id}/context",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The case bundle", body = StoryContextDto),
        (status = 404, description = "No such story", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn story_context(
    State(state): App,
    Settings(settings): Settings,
    IdParam(story_id): IdParam,
    actor: Actor,
) -> Result<Json<StoryContextDto>, ApiError> {
    actor.require_scope("moderation:read")?;
    Ok(Json(
        review_service::story_context(&state.db, &settings, story_id).await?,
    ))
}

/// `GET /api/v1/moderation/chapters/{chapter_id}/context`.
#[utoipa::path(
    get,
    path = "/api/v1/moderation/chapters/{chapter_id}/context",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
    ),
    responses(
        (status = 200, description = "The case bundle", body = ChapterContextDto),
        (status = 404, description = "No such chapter", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn chapter_context(
    State(state): App,
    Settings(settings): Settings,
    IdParam(chapter_id): IdParam,
    actor: Actor,
) -> Result<Json<ChapterContextDto>, ApiError> {
    actor.require_scope("moderation:read")?;
    Ok(Json(
        review_service::chapter_context(&state.db, &settings, chapter_id).await?,
    ))
}

/// `POST …/queue/{story_id}/claim` — reserved for a human moderator.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/queue/{story_id}/claim",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The assignment", body = AssignResponse),
        (status = 403, description = "A service key may not claim", body = ErrorEnvelope),
        (status = 404, description = "Unknown story", body = ErrorEnvelope),
        (status = 409, description = "Already claimed by someone else", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn claim_story(
    State(state): App,
    IdParam(story_id): IdParam,
    actor: Actor,
) -> Result<Json<AssignResponse>, ApiError> {
    let state_dto = review_service::claim(&state.db, &actor, "story", story_id).await?;
    let mut payload = AssignResponse::from_case(state_dto);
    payload.story_id = story_id;
    Ok(Json(payload))
}

/// `POST …/queue/{story_id}/release`.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/queue/{story_id}/release",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The assignment", body = AssignResponse),
        (status = 403, description = "Held by someone else", body = ErrorEnvelope),
        (status = 404, description = "Unknown story", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn release_story(
    State(state): App,
    IdParam(story_id): IdParam,
    actor: Actor,
) -> Result<Json<AssignResponse>, ApiError> {
    let state_dto = review_service::release(&state.db, &actor, "story", story_id).await?;
    let mut payload = AssignResponse::from_case(state_dto);
    payload.story_id = story_id;
    Ok(Json(payload))
}

/// `POST …/queue/{story_id}/reopen` — reserved for a human moderator.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/queue/{story_id}/reopen",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ReasonRequest,
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The reopened story", body = StoryDto),
        (status = 409, description = "Only an automated decision can be reopened", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn reopen_story(
    State(state): App,
    IdParam(story_id): IdParam,
    actor: Actor,
    Body(body): Body<ReasonRequest>,
) -> Result<Json<StoryDto>, ApiError> {
    Ok(Json(
        review_service::reopen_story(
            &state.db,
            &actor,
            story_id,
            body.reason.as_deref().unwrap_or(""),
        )
        .await?,
    ))
}

/// `POST …/chapters/{chapter_id}/claim`.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/chapters/{chapter_id}/claim",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
    ),
    responses(
        (status = 200, description = "The assignment", body = AssignResponse),
        (status = 404, description = "Unknown chapter", body = ErrorEnvelope),
        (status = 409, description = "Already claimed", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn claim_chapter(
    State(state): App,
    IdParam(chapter_id): IdParam,
    actor: Actor,
) -> Result<Json<AssignResponse>, ApiError> {
    let state_dto = review_service::claim(&state.db, &actor, "chapter", chapter_id).await?;
    let case = crate::repo::chapter::get_by_id(&state.db, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    let mut payload = AssignResponse::from_case(state_dto);
    payload.story_id = case.story_id;
    Ok(Json(payload))
}

/// `POST …/chapters/{chapter_id}/release`.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/chapters/{chapter_id}/release",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
    ),
    responses(
        (status = 200, description = "The assignment", body = AssignResponse),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 404, description = "Not found", body = ErrorEnvelope),
        (status = 409, description = "A rule refused it", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn release_chapter(
    State(state): App,
    IdParam(chapter_id): IdParam,
    actor: Actor,
) -> Result<Json<AssignResponse>, ApiError> {
    let state_dto = review_service::release(&state.db, &actor, "chapter", chapter_id).await?;
    let case = crate::repo::chapter::get_by_id(&state.db, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    let mut payload = AssignResponse::from_case(state_dto);
    payload.story_id = case.story_id;
    Ok(Json(payload))
}

/// `POST …/chapters/{chapter_id}/reopen`.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/chapters/{chapter_id}/reopen",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ReasonRequest,
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
    ),
    responses(
        (status = 200, description = "The reopened chapter", body = ChapterDto),
        (status = 409, description = "Only an automated decision can be reopened", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn reopen_chapter(
    State(state): App,
    IdParam(chapter_id): IdParam,
    actor: Actor,
    Body(body): Body<ReasonRequest>,
) -> Result<Json<ChapterDto>, ApiError> {
    Ok(Json(
        review_service::reopen_chapter(
            &state.db,
            &actor,
            chapter_id,
            body.reason.as_deref().unwrap_or(""),
        )
        .await?,
    ))
}

// ── Decisions ──────────────────────────────────────────────────────────────

/// `POST /api/v1/moderation/queue/{story_id}/approve` — publish a pending story.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/queue/{story_id}/approve",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = Option<DecisionRequest>,
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The published story", body = StoryDto),
        (status = 422, description = "The story is not pending review", body = ErrorEnvelope),
        (status = 409, description = "A stale revision", body = ErrorEnvelope),
    )
)]
pub async fn approve_story(
    State(state): App,
    IdParam(story_id): IdParam,
    actor: Actor,
    body: Option<Json<DecisionRequest>>,
) -> Result<Json<StoryDto>, ApiError> {
    actor.require_scope("moderation:decide")?;
    let body = body.map(|Json(value)| value);
    let story =
        review_service::decide_story(&state.db, &actor, story_id, "approve", None, body.as_ref())
            .await?;
    crate::routes::invalidate_story(&state, story_id).await;
    Ok(Json(story))
}

/// `POST …/queue/{story_id}/reject` — the reason is mandatory and audited.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/queue/{story_id}/reject",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ReasonRequest,
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The rejected story", body = StoryDto),
        (status = 422, description = "The reason is missing", body = ErrorEnvelope),
        (status = 409, description = "A stale revision", body = ErrorEnvelope),
    )
)]
pub async fn reject_story(
    State(state): App,
    IdParam(story_id): IdParam,
    actor: Actor,
    Body(body): Body<ReasonRequest>,
) -> Result<Json<StoryDto>, ApiError> {
    actor.require_scope("moderation:decide")?;
    let decision = DecisionRequest {
        expected_revision: body.expected_revision,
        note: body.note.clone(),
    };
    let story = review_service::decide_story(
        &state.db,
        &actor,
        story_id,
        "reject",
        body.reason.as_deref(),
        Some(&decision),
    )
    .await?;
    crate::routes::invalidate_story(&state, story_id).await;
    Ok(Json(story))
}

/// `POST …/queue/{story_id}/unpublish` — take a live story down.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/queue/{story_id}/unpublish",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ReasonRequest,
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The unpublished story", body = StoryDto),
        (status = 422, description = "The reason is missing or the story is not live", body = ErrorEnvelope),
    )
)]
pub async fn unpublish_story(
    State(state): App,
    IdParam(story_id): IdParam,
    actor: Actor,
    Body(body): Body<ReasonRequest>,
) -> Result<Json<StoryDto>, ApiError> {
    actor.require_scope("moderation:decide")?;
    let decision = DecisionRequest {
        expected_revision: body.expected_revision,
        note: body.note.clone(),
    };
    let story = review_service::decide_story(
        &state.db,
        &actor,
        story_id,
        "unpublish",
        body.reason.as_deref(),
        Some(&decision),
    )
    .await?;
    crate::routes::invalidate_story(&state, story_id).await;
    Ok(Json(story))
}

/// `POST …/chapters/{chapter_id}/approve` — publish exactly one chapter.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/chapters/{chapter_id}/approve",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = Option<DecisionRequest>,
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
    ),
    responses(
        (status = 200, description = "The published chapter", body = ChapterDto),
        (status = 422, description = "The chapter is not pending review", body = ErrorEnvelope),
    )
)]
pub async fn approve_chapter(
    State(state): App,
    IdParam(chapter_id): IdParam,
    actor: Actor,
    body: Option<Json<DecisionRequest>>,
) -> Result<Json<ChapterDto>, ApiError> {
    actor.require_scope("moderation:decide")?;
    let body = body.map(|Json(value)| value);
    let chapter = review_service::decide_chapter(
        &state.db,
        &actor,
        chapter_id,
        "approve",
        None,
        body.as_ref(),
    )
    .await?;
    crate::routes::invalidate_chapter(&state, chapter_id).await;
    Ok(Json(chapter))
}

/// `POST …/chapters/{chapter_id}/reject`.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/chapters/{chapter_id}/reject",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ReasonRequest,
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
    ),
    responses(
        (status = 200, description = "The rejected chapter", body = ChapterDto),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 404, description = "Not found", body = ErrorEnvelope),
        (status = 409, description = "A rule refused it", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn reject_chapter(
    State(state): App,
    IdParam(chapter_id): IdParam,
    actor: Actor,
    Body(body): Body<ReasonRequest>,
) -> Result<Json<ChapterDto>, ApiError> {
    actor.require_scope("moderation:decide")?;
    let decision = DecisionRequest {
        expected_revision: body.expected_revision,
        note: body.note.clone(),
    };
    let chapter = review_service::decide_chapter(
        &state.db,
        &actor,
        chapter_id,
        "reject",
        body.reason.as_deref(),
        Some(&decision),
    )
    .await?;
    crate::routes::invalidate_chapter(&state, chapter_id).await;
    Ok(Json(chapter))
}

/// `POST …/chapters/{chapter_id}/unpublish`.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/chapters/{chapter_id}/unpublish",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ReasonRequest,
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
    ),
    responses(
        (status = 200, description = "The unpublished chapter", body = ChapterDto),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 404, description = "Not found", body = ErrorEnvelope),
        (status = 409, description = "A rule refused it", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn unpublish_chapter(
    State(state): App,
    IdParam(chapter_id): IdParam,
    actor: Actor,
    Body(body): Body<ReasonRequest>,
) -> Result<Json<ChapterDto>, ApiError> {
    actor.require_scope("moderation:decide")?;
    let decision = DecisionRequest {
        expected_revision: body.expected_revision,
        note: body.note.clone(),
    };
    let chapter = review_service::decide_chapter(
        &state.db,
        &actor,
        chapter_id,
        "unpublish",
        body.reason.as_deref(),
        Some(&decision),
    )
    .await?;
    crate::routes::invalidate_chapter(&state, chapter_id).await;
    Ok(Json(chapter))
}

// ── Notes and reviews ──────────────────────────────────────────────────────

/// The notes query: the case identity plus an optional kind filter.
#[derive(Debug, Default, Deserialize)]
pub struct NotesQuery {
    pub target_type: Option<String>,
    pub target_id: Option<i64>,
    pub kind: Option<String>,
}

/// `GET /api/v1/moderation/notes` — notes for one case.
#[utoipa::path(
    get,
    path = "/api/v1/moderation/notes",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("target_type" = String, Query, description = "Target type"),
        ("target_id" = i64, Query, description = "Target id"),
        ("kind" = Option<String>, Query, description = "Kind"),
    ),
    responses(
        (status = 200, description = "The notes", body = Vec<NoteDto>),
        (status = 422, description = "A required query value is missing", body = ErrorEnvelope),
    )
)]
pub async fn list_notes(
    State(state): App,
    Query(query): Query<NotesQuery>,
    actor: Actor,
) -> Result<Json<Vec<NoteDto>>, ApiError> {
    actor.require_scope("moderation:read")?;
    let target_type = query
        .target_type
        .ok_or_else(|| ApiError::validation("Field required").with_field("target_type"))?;
    if !["story", "chapter", "report", "user"].contains(&target_type.as_str()) {
        return Err(ApiError::validation(
            "String should match pattern '^(story|chapter|report|user)$'",
        )
        .with_field("target_type"));
    }
    let target_id = query
        .target_id
        .ok_or_else(|| ApiError::validation("Field required").with_field("target_id"))?;
    if let Some(kind) = query.kind.as_deref()
        && !["note", "sanction_proposal"].contains(&kind)
    {
        return Err(ApiError::validation(
            "String should match pattern '^(note|sanction_proposal)$'",
        )
        .with_field("kind"));
    }
    Ok(Json(
        review_service::list_notes(
            &state.db,
            &target_type,
            target_id,
            query.kind.as_deref(),
            100,
        )
        .await?,
    ))
}

/// `POST /api/v1/moderation/notes` — add a note or a sanction proposal to a case.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/notes",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = NoteCreateRequest,
    responses(
        (status = 201, description = "The note", body = NoteDto),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn create_note(
    State(state): App,
    actor: Actor,
    Body(body): Body<NoteCreateRequest>,
) -> Result<(http::StatusCode, Json<NoteDto>), ApiError> {
    actor.require_scope("moderation:review")?;
    let request = crate::dto::review::NoteCreateRequest {
        target_type: body.target_type,
        target_id: body.target_id,
        report_kind: body.report_kind,
        kind: body.kind,
        body: body.body,
    };
    Ok((
        http::StatusCode::CREATED,
        Json(review_service::add_note(&state.db, &actor, &request).await?),
    ))
}

/// `POST /api/v1/moderation/reviews` — record one review decision.
#[utoipa::path(
    post,
    path = "/api/v1/moderation/reviews",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ReviewCreateRequest,
    responses(
        (status = 201, description = "The recorded review", body = ReviewDto),
        (status = 200, description = "The same review, already recorded", body = ReviewDto),
        (status = 409, description = "A rule refused the decision", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn create_review(
    State(state): App,
    Settings(settings): Settings,
    actor: Actor,
    Body(body): Body<ReviewCreateRequest>,
) -> Result<axum::response::Response, ApiError> {
    use axum::response::IntoResponse;

    actor.require_scope("moderation:review")?;
    let (review, created) =
        review_service::create_review(&state.db, &settings, &actor, &body).await?;
    Ok((
        if created {
            http::StatusCode::CREATED
        } else {
            http::StatusCode::OK
        },
        Json(review),
    )
        .into_response())
}

// ── Reports ────────────────────────────────────────────────────────────────

/// `POST /api/v1/reports/content` — a policy violation report.
#[utoipa::path(
    post,
    path = "/api/v1/reports/content",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ContentReportCreate,
    responses(
        (status = 201, description = "The report", body = ReportDto),
        (status = 404, description = "The target does not exist", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn create_content_report(
    State(state): App,
    Settings(settings): Settings,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<ContentReportCreate>,
) -> Result<(http::StatusCode, Json<ReportDto>), ApiError> {
    Ok((
        http::StatusCode::CREATED,
        Json(
            moderation_service::create_content_report(&state.db, &settings, user_id, &body).await?,
        ),
    ))
}

/// `POST /api/v1/reports/copyright` — a DMCA request.
///
/// **No session is required** (F-96). A rightsholder who has never signed up has to be able to file
/// a notice, and the safe-harbour process expects the platform to accept it; the report carries the
/// complainant's own name, address, e-mail and signature. A signed-in reporter is recorded as such,
/// which is what the repeat-infringer check counts.
#[utoipa::path(
    post,
    path = "/api/v1/reports/copyright",
    tag = "moderation",
    request_body = CopyrightReportCreate,
    responses(
        (status = 201, description = "The report", body = ReportDto),
        (status = 404, description = "The target does not exist", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
        (status = 429, description = "Too many notices from this address", body = ErrorEnvelope),
    )
)]
pub async fn create_copyright_report(
    State(state): App,
    OptionalUser(reporter_id): OptionalUser,
    Body(body): Body<CopyrightReportCreate>,
) -> Result<(http::StatusCode, Json<ReportDto>), ApiError> {
    Ok((
        http::StatusCode::CREATED,
        Json(moderation_service::create_copyright_report(&state.db, reporter_id, &body).await?),
    ))
}

/// `POST /api/v1/reports/error` — an error or typo report.
#[utoipa::path(
    post,
    path = "/api/v1/reports/error",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ErrorReportCreate,
    responses(
        (status = 201, description = "The report", body = ReportDto),
        (status = 404, description = "The chapter does not exist", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn create_error_report(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<ErrorReportCreate>,
) -> Result<(http::StatusCode, Json<ReportDto>), ApiError> {
    Ok((
        http::StatusCode::CREATED,
        Json(moderation_service::create_error_report(&state.db, user_id, &body).await?),
    ))
}

/// The report list query string.
///
/// Every field here is read (ADR-111's parity gate fails the build otherwise) and every closed
/// vocabulary is validated in `service::moderation::report_filters` (ADR-112) — until then
/// `ai_status`, `priority`, `assigned_to` and `sort` were declared and dropped.
#[derive(Debug, Default, Deserialize)]
pub struct ReportQuery {
    pub status: Option<String>,
    pub target_type: Option<String>,
    /// Report an error against one chapter: the report's target, narrowed to `chapter`.
    pub chapter_id: Option<i64>,
    pub ai_status: Option<String>,
    pub priority: Option<String>,
    /// `me` | `self` | `unassigned` | `all` | a user id.
    pub assigned_to: Option<String>,
    /// `newest` (default), `oldest` or `priority`.
    pub sort: Option<String>,
    pub skip: Option<String>,
    pub limit: Option<String>,
}

/// One list handler per kind; the three differ only in the vocabulary they validate.
async fn list_kind(
    state: &kuytu_core::AppState,
    kind: &str,
    query: ReportQuery,
    actor: &Actor,
    settings: &crate::service::settings::SettingsService,
) -> Result<axum::response::Response, ApiError> {
    let page = Pagination::from_query(
        &RawPagination {
            skip: query.skip,
            limit: query.limit,
        },
        settings,
        Some(50),
    )?;
    let input = moderation_service::ReportListInput {
        status: query.status.as_deref(),
        target_type: query.target_type.as_deref(),
        chapter_id: query.chapter_id,
        ai_status: query.ai_status.as_deref(),
        priority: query.priority.as_deref(),
        assigned_to: query.assigned_to.as_deref(),
        sort: query.sort.as_deref(),
    };
    let (items, total) = moderation_service::list_reports(
        &state.db,
        kind,
        &input,
        actor.user_id,
        page.skip,
        page.limit,
    )
    .await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `GET /api/v1/reports/content`.
#[utoipa::path(
    get,
    path = "/api/v1/reports/content",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("status" = Option<String>, Query, description = "Status"),
        ("target_type" = Option<String>, Query, description = "Target type"),
        ("ai_status" = Option<String>, Query, description = "Ai status"),
        ("priority" = Option<String>, Query, description = "Priority"),
        ("assigned_to" = Option<String>, Query, description = "Assigned to"),
        ("sort" = Option<String>, Query, description = "Sort"),
        ("skip" = Option<i64>, Query, description = "Skip"),
        ("limit" = Option<i64>, Query, description = "Limit"),
    ),
    responses(
        (status = 200, description = "The reports", body = Vec<ReportDto>),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 422, description = "An invalid status", body = ErrorEnvelope),
    )
)]
pub async fn list_content_reports(
    State(state): App,
    Query(query): Query<ReportQuery>,
    actor: Actor,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    actor.require_scope("reports:triage")?;
    list_kind(&state, "content", query, &actor, &settings).await
}

/// `GET /api/v1/reports/copyright`.
#[utoipa::path(
    get,
    path = "/api/v1/reports/copyright",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("status" = Option<String>, Query, description = "Status"),
        ("target_type" = Option<String>, Query, description = "Target type"),
        ("ai_status" = Option<String>, Query, description = "Ai status"),
        ("priority" = Option<String>, Query, description = "Priority"),
        ("assigned_to" = Option<String>, Query, description = "Assigned to"),
        ("sort" = Option<String>, Query, description = "Sort"),
        ("skip" = Option<i64>, Query, description = "Skip"),
        ("limit" = Option<i64>, Query, description = "Limit"),
    ),
    responses(
        (status = 200, description = "The reports", body = Vec<ReportDto>),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 422, description = "An invalid status", body = ErrorEnvelope),
    )
)]
pub async fn list_copyright_reports(
    State(state): App,
    Query(query): Query<ReportQuery>,
    actor: Actor,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    actor.require_scope("reports:triage")?;
    list_kind(&state, "copyright", query, &actor, &settings).await
}

/// `GET /api/v1/reports/error`.
#[utoipa::path(
    get,
    path = "/api/v1/reports/error",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("status" = Option<String>, Query, description = "Status"),
        ("chapter_id" = Option<i64>, Query, description = "Chapter id"),
        ("ai_status" = Option<String>, Query, description = "Ai status"),
        ("priority" = Option<String>, Query, description = "Priority"),
        ("assigned_to" = Option<String>, Query, description = "Assigned to"),
        ("sort" = Option<String>, Query, description = "Sort"),
        ("skip" = Option<i64>, Query, description = "Skip"),
        ("limit" = Option<i64>, Query, description = "Limit"),
    ),
    responses(
        (status = 200, description = "The reports", body = Vec<ReportDto>),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 422, description = "An invalid status", body = ErrorEnvelope),
    )
)]
pub async fn list_error_reports(
    State(state): App,
    Query(query): Query<ReportQuery>,
    actor: Actor,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    actor.require_scope("reports:triage")?;
    list_kind(&state, "error", query, &actor, &settings).await
}

/// `GET /api/v1/reports/{kind}/{report_id}`.
async fn get_kind(
    state: &kuytu_core::AppState,
    actor: &crate::extract::actor::Actor,
    kind: &str,
    report_id: i64,
) -> Result<Json<crate::dto::review::ReportCaseDto>, ApiError> {
    Ok(Json(
        review_service::report_detail(&state.db, actor, kind, report_id).await?,
    ))
}

/// `GET /api/v1/reports/content/{report_id}`.
#[utoipa::path(
    get,
    path = "/api/v1/reports/content/{report_id}",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("report_id" = i64, Path, description = "Report id"),
    ),
    responses(
        (status = 200, description = "The report", body = ReportCaseDto),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 404, description = "Not found", body = ErrorEnvelope),
        (status = 409, description = "A rule refused it", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn get_content_report(
    State(state): App,
    IdParam(report_id): IdParam,
    actor: Actor,
) -> Result<Json<crate::dto::review::ReportCaseDto>, ApiError> {
    actor.require_scope("reports:triage")?;
    get_kind(&state, &actor, "content", report_id).await
}

/// `GET /api/v1/reports/copyright/{report_id}`.
#[utoipa::path(
    get,
    path = "/api/v1/reports/copyright/{report_id}",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("report_id" = i64, Path, description = "Report id"),
    ),
    responses(
        (status = 200, description = "The report", body = ReportCaseDto),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 404, description = "Not found", body = ErrorEnvelope),
        (status = 409, description = "A rule refused it", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn get_copyright_report(
    State(state): App,
    IdParam(report_id): IdParam,
    actor: Actor,
) -> Result<Json<crate::dto::review::ReportCaseDto>, ApiError> {
    actor.require_scope("reports:triage")?;
    get_kind(&state, &actor, "copyright", report_id).await
}

/// `GET /api/v1/reports/error/{report_id}`.
#[utoipa::path(
    get,
    path = "/api/v1/reports/error/{report_id}",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("report_id" = i64, Path, description = "Report id"),
    ),
    responses(
        (status = 200, description = "The report", body = ReportCaseDto),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 404, description = "Not found", body = ErrorEnvelope),
        (status = 409, description = "A rule refused it", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn get_error_report(
    State(state): App,
    IdParam(report_id): IdParam,
    actor: Actor,
) -> Result<Json<crate::dto::review::ReportCaseDto>, ApiError> {
    actor.require_scope("reports:triage")?;
    get_kind(&state, &actor, "error", report_id).await
}

/// `PATCH /api/v1/reports/{kind}/{report_id}` — advance the lifecycle and/or the triage state.
async fn patch_kind(
    state: &kuytu_core::AppState,
    actor: &Actor,
    kind: &str,
    report_id: i64,
    body: ReportUpdate,
) -> Result<Json<ReportDto>, ApiError> {
    Ok(Json(
        review_service::update_report(&state.db, actor, kind, report_id, &body).await?,
    ))
}

/// `PATCH /api/v1/reports/content/{report_id}`.
#[utoipa::path(
    patch,
    path = "/api/v1/reports/content/{report_id}",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ReportUpdate,
    params(
        ("report_id" = i64, Path, description = "Report id"),
    ),
    responses(
        (status = 200, description = "The report", body = ReportDto),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 404, description = "Not found", body = ErrorEnvelope),
        (status = 409, description = "A rule refused it", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn update_content_report(
    State(state): App,
    IdParam(report_id): IdParam,
    actor: Actor,
    Body(body): Body<ReportUpdate>,
) -> Result<Json<ReportDto>, ApiError> {
    actor.require_scope("reports:triage")?;
    patch_kind(&state, &actor, "content", report_id, body).await
}

/// `PATCH /api/v1/reports/copyright/{report_id}`.
#[utoipa::path(
    patch,
    path = "/api/v1/reports/copyright/{report_id}",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ReportUpdate,
    params(
        ("report_id" = i64, Path, description = "Report id"),
    ),
    responses(
        (status = 200, description = "The report", body = ReportDto),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 404, description = "Not found", body = ErrorEnvelope),
        (status = 409, description = "A rule refused it", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn update_copyright_report(
    State(state): App,
    IdParam(report_id): IdParam,
    actor: Actor,
    Body(body): Body<ReportUpdate>,
) -> Result<Json<ReportDto>, ApiError> {
    actor.require_scope("reports:triage")?;
    patch_kind(&state, &actor, "copyright", report_id, body).await
}

/// `PATCH /api/v1/reports/error/{report_id}`.
#[utoipa::path(
    patch,
    path = "/api/v1/reports/error/{report_id}",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = ReportUpdate,
    params(
        ("report_id" = i64, Path, description = "Report id"),
    ),
    responses(
        (status = 200, description = "The report", body = ReportDto),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 404, description = "Not found", body = ErrorEnvelope),
        (status = 409, description = "A rule refused it", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn update_error_report(
    State(state): App,
    IdParam(report_id): IdParam,
    actor: Actor,
    Body(body): Body<ReportUpdate>,
) -> Result<Json<ReportDto>, ApiError> {
    actor.require_scope("reports:triage")?;
    patch_kind(&state, &actor, "error", report_id, body).await
}
