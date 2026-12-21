//! `/api/v1/stories/{story_id}/chapters…` — the chapter surface.
//!
//! Reading is public for published stories; everything else belongs to the story's author, which the
//! service enforces on every write.

use axum::Json;
use axum::extract::{Query, State};
use kuytu_core::error::ApiError;

use crate::dto::auth::MessageResponse as MessageDto;
use crate::dto::chapter::{
    AutosaveRequest, AutosaveSavedDto, ChapterCreateRequest, ChapterDto, ChapterListDto,
    ChapterUpdateRequest,
};
use crate::dto::common::ErrorEnvelope;
use crate::extract::client::ClientMeta;
use crate::extract::settings::Settings;
use crate::routes::stories::OptionalViewer;
use crate::routes::{App, Body, IdParam};
use crate::service::chapter as chapter_service;
use crate::service::pagination::{Pagination, RawPagination};
use crate::service::story as story_service;
use crate::service::views as views_service;

/// The story and chapter pair every nested route carries.
#[derive(Debug, serde::Deserialize)]
pub struct ChapterPath {
    pub story_id: i64,
    pub chapter_id: i64,
}

/// Axum needs the two ids from one path; the rejection is the documented 422.
impl<S> axum::extract::FromRequestParts<S> for ChapterPath
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut http::request::Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        let params = axum::extract::Path::<(i64, i64)>::from_request_parts(parts, state)
            .await
            .map_err(|rejection| crate::routes::path_error(rejection, "chapter_id"))?;
        Ok(Self {
            story_id: params.0.0,
            chapter_id: params.0.1,
        })
    }
}

/// `GET /api/v1/stories/{story_id}/chapters` — the table of contents.
#[utoipa::path(
    get,
    path = "/api/v1/stories/{story_id}/chapters",
    tag = "content",
    params(
        ("story_id" = i64, Path, description = "Story id"),
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (bounded by the configured maximum)"),
    ),
    responses(
        (status = 200, description = "Chapters in reading order", body = Vec<ChapterListDto>),
        (status = 404, description = "No such story, or it is not published", body = ErrorEnvelope),
        (status = 422, description = "A bound or an id was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_chapters(
    State(state): App,
    IdParam(story_id): IdParam,
    viewer: OptionalViewer,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let page = Pagination::from_query(&raw, &settings, Some(100))?;
    // The body stays a plain array; the number of chapters **this viewer can see** travels in
    // `X-Total-Count` (ADR-119), so the reader's proxy can tell a missing reading order from one
    // on a later page instead of treating a full page as "unknown".
    let (items, total) =
        chapter_service::list_by_story(&state.db, story_id, viewer.0, page.skip, page.limit)
            .await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `GET /api/v1/stories/{story_id}/chapters/{chapter_id}` — chapter content.
#[utoipa::path(
    get,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}",
    tag = "content",
    params(
        ("story_id" = i64, Path, description = "Story id"),
        ("chapter_id" = i64, Path, description = "Chapter id"),
    ),
    responses(
        (status = 200, description = "The chapter", body = ChapterDto),
        (status = 404, description = "No such chapter", body = ErrorEnvelope),
        (status = 402, description = "The chapter is paid", body = ErrorEnvelope),
        (status = 422, description = "An id was not an integer", body = ErrorEnvelope),
    )
)]
pub async fn get_chapter(
    State(state): App,
    parts: ChapterPath,
    viewer: OptionalViewer,
    client: ClientMeta,
) -> Result<Json<ChapterDto>, ApiError> {
    let viewer = viewer.0;
    let chapter =
        chapter_service::get_by_id(&state.db, parts.story_id, parts.chapter_id, viewer.clone())
            .await?;

    // A readable chapter read is a view (ADR-136). Counting happens only after visibility and the
    // paywall passed above, and the counter is best effort: it can never fail this request.
    if let Ok(story) = story_service::load(&state.db, parts.story_id).await {
        if views_service::counts_as_view(&story, &viewer) {
            let visitor = views_service::visitor_digest(
                viewer.as_ref().map(|(id, _)| *id),
                &client.identifier,
                &client.user_agent,
            );
            let mut redis = state.redis.clone();
            views_service::record(&state.db, &mut redis, story.id, &visitor).await;
        }
    }

    Ok(Json(chapter))
}

/// `POST /api/v1/stories/{story_id}/chapters` — add a chapter (author only).
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/chapters",
    tag = "content",
    security(("bearer" = [])),
    request_body = ChapterCreateRequest,
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 201, description = "The new draft chapter", body = ChapterDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such story", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn create_chapter(
    State(state): App,
    IdParam(story_id): IdParam,
    actor: crate::extract::verified::VerifiedUser,
    Body(body): Body<ChapterCreateRequest>,
) -> Result<(http::StatusCode, Json<ChapterDto>), ApiError> {
    let chapter = chapter_service::create(&state.db, story_id, actor.0, &body).await?;
    crate::routes::invalidate_story(&state, story_id).await;
    Ok((http::StatusCode::CREATED, Json(chapter)))
}

/// `PATCH …/chapters/{chapter_id}` — edit; a published chapter is resubmitted.
#[utoipa::path(
    patch,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}",
    tag = "content",
    security(("bearer" = [])),
    request_body = ChapterUpdateRequest,
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The chapter", body = ChapterDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such chapter", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn update_chapter(
    State(state): App,
    parts: ChapterPath,
    actor: crate::extract::verified::VerifiedUser,
    Body(body): Body<ChapterUpdateRequest>,
) -> Result<Json<ChapterDto>, ApiError> {
    let chapter =
        chapter_service::update(&state.db, parts.story_id, parts.chapter_id, actor.0, &body)
            .await?;
    crate::routes::invalidate_story(&state, parts.story_id).await;
    Ok(Json(chapter))
}

/// `DELETE …/chapters/{chapter_id}`.
#[utoipa::path(
    delete,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}",
    tag = "content",
    security(("bearer" = [])),
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "Deleted", body = MessageDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such chapter", body = ErrorEnvelope),
        (status = 422, description = "The chapter is published", body = ErrorEnvelope),
    )
)]
pub async fn delete_chapter(
    State(state): App,
    parts: ChapterPath,
    actor: crate::extract::verified::VerifiedUser,
) -> Result<Json<MessageDto>, ApiError> {
    chapter_service::soft_delete(&state.db, parts.story_id, parts.chapter_id, actor.0).await?;
    crate::routes::invalidate_story(&state, parts.story_id).await;
    Ok(Json(MessageDto::new("Chapter deleted successfully")))
}

/// `POST …/chapters/{chapter_id}/submit` — queue a chapter for review (author only).
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}/submit",
    tag = "content",
    security(("bearer" = [])),
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The submitted chapter", body = ChapterDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such chapter", body = ErrorEnvelope),
        (status = 422, description = "The chapter cannot be submitted", body = ErrorEnvelope),
    )
)]
pub async fn submit_chapter(
    State(state): App,
    parts: ChapterPath,
    actor: crate::extract::verified::VerifiedUser,
) -> Result<Json<ChapterDto>, ApiError> {
    let chapter =
        chapter_service::submit(&state.db, parts.story_id, parts.chapter_id, actor.0).await?;
    crate::routes::invalidate_story(&state, parts.story_id).await;
    Ok(Json(chapter))
}

/// `POST …/chapters/{chapter_id}/withdraw` — back to draft (author only).
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}/withdraw",
    tag = "content",
    security(("bearer" = [])),
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The withdrawn chapter", body = ChapterDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such chapter", body = ErrorEnvelope),
        (status = 422, description = "The chapter is not pending review", body = ErrorEnvelope),
    )
)]
pub async fn withdraw_chapter(
    State(state): App,
    parts: ChapterPath,
    actor: crate::extract::verified::VerifiedUser,
) -> Result<Json<ChapterDto>, ApiError> {
    let chapter =
        chapter_service::withdraw(&state.db, parts.story_id, parts.chapter_id, actor.0).await?;
    crate::routes::invalidate_story(&state, parts.story_id).await;
    Ok(Json(chapter))
}

/// `POST …/chapters/{chapter_id}/unpublish` — hide a published chapter (author only).
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}/unpublish",
    operation_id = "unpublish_chapter_as_author",
    tag = "content",
    security(("bearer" = [])),
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The unpublished chapter", body = ChapterDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such chapter", body = ErrorEnvelope),
        (status = 422, description = "The chapter is not published", body = ErrorEnvelope),
    )
)]
pub async fn unpublish_chapter(
    State(state): App,
    parts: ChapterPath,
    actor: crate::extract::verified::VerifiedUser,
) -> Result<Json<ChapterDto>, ApiError> {
    let chapter =
        chapter_service::unpublish(&state.db, parts.story_id, parts.chapter_id, actor.0).await?;
    crate::routes::invalidate_story(&state, parts.story_id).await;
    Ok(Json(chapter))
}

/// `POST …/chapters/{chapter_id}/autosave` — store a draft.
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}/autosave",
    tag = "content",
    security(("bearer" = [])),
    request_body = AutosaveRequest,
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The new version", body = AutosaveSavedDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such chapter", body = ErrorEnvelope),
        (status = 422, description = "The content failed validation", body = ErrorEnvelope),
    )
)]
pub async fn save_autosave(
    State(state): App,
    parts: ChapterPath,
    actor: crate::extract::verified::VerifiedUser,
    Body(body): Body<AutosaveRequest>,
) -> Result<Json<AutosaveSavedDto>, ApiError> {
    Ok(Json(
        chapter_service::save_autosave(
            &state.db,
            parts.story_id,
            parts.chapter_id,
            actor.0,
            &body.content,
        )
        .await?,
    ))
}

/// `GET …/chapters/{chapter_id}/autosave` — read the saved draft.
#[utoipa::path(
    get,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}/autosave",
    tag = "content",
    security(("bearer" = [])),
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The saved draft", body = crate::dto::chapter::AutosaveDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No autosave found", body = ErrorEnvelope),
        (status = 422, description = "An id was not an integer", body = ErrorEnvelope),
    )
)]
pub async fn get_autosave(
    State(state): App,
    parts: ChapterPath,
    actor: crate::extract::verified::VerifiedUser,
) -> Result<Json<crate::dto::chapter::AutosaveDto>, ApiError> {
    let autosave =
        chapter_service::get_autosave(&state.db, parts.story_id, parts.chapter_id, actor.0).await?;
    autosave.map(Json).ok_or_else(|| {
        ApiError::new(
            http::StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "No autosave found",
        )
    })
}
