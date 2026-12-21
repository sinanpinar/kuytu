//! `/api/v1/stories/{id}/like|favorite|social`, follows, comments, reading progress, notifications
//! and the blocklist.
//!
//! Two extractor rules carry the authorization model: a personal action uses [`VerifiedUser`] (the
//! email gate included) and a public read uses [`OptionalViewer`] (a missing token is anonymous, not
//! an error). None of these handlers reads a user id from the body.

use axum::Json;
use axum::extract::{Query, State};
use kuytu_core::error::ApiError;

use crate::dto::auth::MessageResponse;
use crate::dto::common::ErrorEnvelope;
use crate::dto::social::{
    CommentCreateRequest, CommentDto, CommentUpdateRequest, MarkAllReadDto, NotificationDto,
    ReadingProgressDto, ReadingProgressRequest, SocialStateDto, ToggleDto, UnreadCountDto,
};
use crate::dto::user::UserPublicDto;
use crate::extract::settings::Settings;
use crate::extract::verified::VerifiedUser;
use crate::routes::chapters::ChapterPath;
use crate::routes::stories::OptionalViewer;
use crate::routes::{App, Body, IdParam};
use crate::service::pagination::{Pagination, RawPagination};
use crate::service::social as social_service;

/// `POST /api/v1/stories/{story_id}/like` — toggle a like.
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/like",
    tag = "social",
    security(("bearer" = [])),
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The new state and the counter", body = ToggleDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 404, description = "No such published story", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn toggle_like(
    State(state): App,
    IdParam(story_id): IdParam,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<ToggleDto>, ApiError> {
    let toggled = social_service::toggle_like(&state.db, story_id, user_id).await?;
    // The detail payload carries the counters (ADR-136): drop its cached copy so the click is
    // reflected on the next read instead of at the end of the cache TTL.
    let mut redis = state.redis.clone();
    crate::service::cache::invalidate_detail(&mut redis, story_id).await;
    Ok(Json(toggled))
}

/// `POST /api/v1/stories/{story_id}/favorite` — toggle a favourite.
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/favorite",
    tag = "social",
    security(("bearer" = [])),
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The new state and the counter", body = ToggleDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 404, description = "No such published story", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn toggle_favorite(
    State(state): App,
    IdParam(story_id): IdParam,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<ToggleDto>, ApiError> {
    let toggled = social_service::toggle_favorite(&state.db, story_id, user_id).await?;
    let mut redis = state.redis.clone();
    crate::service::cache::invalidate_detail(&mut redis, story_id).await;
    Ok(Json(toggled))
}

/// `GET /api/v1/stories/{story_id}/social` — viewer flags plus the public counters.
#[utoipa::path(
    get,
    path = "/api/v1/stories/{story_id}/social",
    tag = "social",
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The social island state", body = SocialStateDto),
        (status = 404, description = "No such published story", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn story_social_state(
    State(state): App,
    IdParam(story_id): IdParam,
    viewer: OptionalViewer,
) -> Result<Json<SocialStateDto>, ApiError> {
    let viewer = viewer.0.map(|(id, _)| id);
    Ok(Json(
        social_service::story_social_state(&state.db, story_id, viewer).await?,
    ))
}

/// `GET /api/v1/users/{user_id}/favorites` — the caller's own favourited story ids.
#[utoipa::path(
    get,
    path = "/api/v1/users/{user_id}/favorites",
    tag = "social",
    security(("bearer" = [])),
    params(
        ("skip" = Option<i64>, Query, description = "Skip"),
        ("limit" = Option<i64>, Query, description = "Limit"),
        ("user_id" = i64, Path, description = "User id"),
    ),
    responses(
        (status = 200, description = "Favourited story ids", body = Vec<i64>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 403, description = "Not your own favourites", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_favorites(
    State(state): App,
    IdParam(user_id): IdParam,
    VerifiedUser(caller_id): VerifiedUser,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<Json<Vec<i64>>, ApiError> {
    let page = Pagination::from_query(&raw, &settings, None)?;
    Ok(Json(
        social_service::favorite_story_ids(&state.db, user_id, caller_id, page.skip, page.limit)
            .await?,
    ))
}

/// `POST /api/v1/users/{user_id}/follow` — toggle a follow.
#[utoipa::path(
    post,
    path = "/api/v1/users/{user_id}/follow",
    tag = "social",
    security(("bearer" = [])),
    params(
        ("user_id" = i64, Path, description = "User id"),
    ),
    responses(
        (status = 200, description = "The new state and the counter", body = ToggleDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 403, description = "A block stands between the two accounts", body = ErrorEnvelope),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "Following yourself", body = ErrorEnvelope),
    )
)]
pub async fn toggle_follow(
    State(state): App,
    IdParam(user_id): IdParam,
    VerifiedUser(caller_id): VerifiedUser,
) -> Result<Json<ToggleDto>, ApiError> {
    Ok(Json(
        social_service::toggle_follow(&state.db, user_id, caller_id).await?,
    ))
}

/// `GET /api/v1/users/{user_id}/social` — viewer follow state plus the follower count.
#[utoipa::path(
    get,
    path = "/api/v1/users/{user_id}/social",
    tag = "social",
    params(
        ("user_id" = i64, Path, description = "User id"),
    ),
    responses(
        (status = 200, description = "The profile's social state", body = SocialStateDto),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn user_social_state(
    State(state): App,
    IdParam(user_id): IdParam,
    viewer: OptionalViewer,
) -> Result<Json<SocialStateDto>, ApiError> {
    let viewer = viewer.0.map(|(id, _)| id);
    Ok(Json(
        social_service::user_social_state(&state.db, user_id, viewer).await?,
    ))
}

/// `GET /api/v1/users/{user_id}/followers` — public profiles, newest follow first.
#[utoipa::path(
    get,
    path = "/api/v1/users/{user_id}/followers",
    tag = "social",
    params(
        ("user_id" = i64, Path, description = "User id"),
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size"),
    ),
    responses(
        (status = 200, description = "The followers", body = Vec<UserPublicDto>),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_followers(
    State(state): App,
    IdParam(user_id): IdParam,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let page = Pagination::from_query(&raw, &settings, None)?;
    let (items, total) =
        social_service::followers(&state.db, user_id, page.skip, page.limit).await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `GET /api/v1/users/{user_id}/following` — public profiles of the accounts followed.
#[utoipa::path(
    get,
    path = "/api/v1/users/{user_id}/following",
    tag = "social",
    params(
        ("user_id" = i64, Path, description = "User id"),
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size"),
    ),
    responses(
        (status = 200, description = "The accounts followed", body = Vec<UserPublicDto>),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_following(
    State(state): App,
    IdParam(user_id): IdParam,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let page = Pagination::from_query(&raw, &settings, None)?;
    let (items, total) =
        social_service::following(&state.db, user_id, page.skip, page.limit).await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `POST /api/v1/stories/{story_id}/chapters/{chapter_id}/comments` — add a comment.
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}/comments",
    tag = "social",
    security(("bearer" = [])),
    request_body = CommentCreateRequest,
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 201, description = "The new comment", body = CommentDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 403, description = "A block stands between the commenter and the author", body = ErrorEnvelope),
        (status = 404, description = "No such published chapter", body = ErrorEnvelope),
        (status = 422, description = "The content failed validation", body = ErrorEnvelope),
    )
)]
pub async fn create_comment(
    State(state): App,
    parts: ChapterPath,
    VerifiedUser(author_id): VerifiedUser,
    Body(body): Body<CommentCreateRequest>,
) -> Result<(http::StatusCode, Json<CommentDto>), ApiError> {
    let comment = social_service::create_comment(
        &state.db,
        parts.story_id,
        parts.chapter_id,
        author_id,
        &body,
    )
    .await?;
    Ok((http::StatusCode::CREATED, Json(comment)))
}

/// `GET /api/v1/stories/{story_id}/chapters/{chapter_id}/comments` — the thread, oldest first.
///
/// Answers `X-Total-Count` so the reader's list can page past one screen (ADR-138), and `404`
/// when the chapter is no longer live: the thread of an unpublished or deleted chapter must not
/// answer to an id (ADR-138).
#[utoipa::path(
    get,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}/comments",
    tag = "social",
    params(
        ("story_id" = i64, Path, description = "Story id"),
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
    ),
    responses(
        (status = 200, description = "The comments", body = Vec<CommentDto>),
        (status = 404, description = "No such published chapter", body = ErrorEnvelope),
        (status = 422, description = "A bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_comments(
    State(state): App,
    parts: ChapterPath,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let page = Pagination::from_query(&raw, &settings, Some(50))?;
    let (items, total) = social_service::list_comments(
        &state.db,
        parts.story_id,
        parts.chapter_id,
        page.skip,
        page.limit,
    )
    .await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `PATCH /api/v1/comments/{comment_id}` — edit an own comment.
#[utoipa::path(
    patch,
    path = "/api/v1/comments/{comment_id}",
    tag = "social",
    security(("bearer" = [])),
    request_body = CommentUpdateRequest,
    params(
        ("comment_id" = i64, Path, description = "Comment id"),
    ),
    responses(
        (status = 200, description = "The edited comment", body = CommentDto),
        (status = 403, description = "Not the author of the comment", body = ErrorEnvelope),
        (status = 404, description = "No such comment", body = ErrorEnvelope),
        (status = 422, description = "The content failed validation", body = ErrorEnvelope),
    )
)]
pub async fn update_comment(
    State(state): App,
    IdParam(comment_id): IdParam,
    VerifiedUser(author_id): VerifiedUser,
    Body(body): Body<CommentUpdateRequest>,
) -> Result<Json<CommentDto>, ApiError> {
    Ok(Json(
        social_service::update_comment(&state.db, comment_id, author_id, &body).await?,
    ))
}

/// `DELETE /api/v1/comments/{comment_id}` — soft-delete an own comment.
#[utoipa::path(
    delete,
    path = "/api/v1/comments/{comment_id}",
    tag = "social",
    security(("bearer" = [])),
    params(
        ("comment_id" = i64, Path, description = "Comment id"),
    ),
    responses(
        (status = 200, description = "Deleted", body = MessageResponse),
        (status = 403, description = "Not the author of the comment", body = ErrorEnvelope),
        (status = 404, description = "No such comment", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn delete_comment(
    State(state): App,
    IdParam(comment_id): IdParam,
    VerifiedUser(author_id): VerifiedUser,
) -> Result<Json<MessageResponse>, ApiError> {
    social_service::delete_comment(&state.db, comment_id, author_id).await?;
    Ok(Json(MessageResponse::new("Comment deleted successfully")))
}

/// `PATCH /api/v1/reading-progress/{story_id}/{chapter_id}` — store the position.
#[utoipa::path(
    patch,
    path = "/api/v1/reading-progress/{story_id}/{chapter_id}",
    tag = "social",
    security(("bearer" = [])),
    request_body = ReadingProgressRequest,
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The stored position", body = ReadingProgressDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 404, description = "No such published chapter", body = ErrorEnvelope),
        (status = 422, description = "A negative position", body = ErrorEnvelope),
    )
)]
pub async fn update_reading_progress(
    State(state): App,
    parts: ChapterPath,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<ReadingProgressRequest>,
) -> Result<Json<ReadingProgressDto>, ApiError> {
    let position = social_service::upsert_reading_progress(
        &state.db,
        parts.story_id,
        parts.chapter_id,
        user_id,
        body.position,
    )
    .await?;
    Ok(Json(ReadingProgressDto { position }))
}

/// `GET /api/v1/notifications` — the caller's notifications, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/notifications",
    tag = "social",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
        ("unread_only" = Option<bool>, Query, description = "Only unread notifications"),
    ),
    responses(
        (status = 200, description = "The notifications", body = Vec<NotificationDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_notifications(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
    Query(pairs): Query<Vec<(String, String)>>,
    Settings(settings): Settings,
) -> Result<Json<Vec<NotificationDto>>, ApiError> {
    let mut raw = RawPagination::default();
    let mut unread_only = false;
    for (key, value) in pairs {
        match key.as_str() {
            "skip" => raw.skip = Some(value),
            "limit" => raw.limit = Some(value),
            "unread_only" => {
                unread_only = value.eq_ignore_ascii_case("true") || value == "1";
            }
            _ => {}
        }
    }
    let page = Pagination::from_query(&raw, &settings, Some(50))?;
    Ok(Json(
        social_service::notifications(&state.db, user_id, page.skip, page.limit, unread_only)
            .await?,
    ))
}

/// `GET /api/v1/notifications/unread-count` — the header badge.
#[utoipa::path(
    get,
    path = "/api/v1/notifications/unread-count",
    tag = "social",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The unread total", body = UnreadCountDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
    )
)]
pub async fn unread_notification_count(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<UnreadCountDto>, ApiError> {
    Ok(Json(UnreadCountDto {
        count: social_service::unread_count(&state.db, user_id).await?,
    }))
}

/// `PATCH /api/v1/notifications/read-all` — mark every unread row read (idempotent).
#[utoipa::path(
    patch,
    path = "/api/v1/notifications/read-all",
    tag = "social",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "How many rows changed", body = MarkAllReadDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
    )
)]
pub async fn mark_all_notifications_read(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<MarkAllReadDto>, ApiError> {
    Ok(Json(MarkAllReadDto {
        updated: social_service::mark_all_read(&state.db, user_id).await?,
    }))
}

/// `PATCH /api/v1/notifications/{notification_id}/read` — mark one read.
#[utoipa::path(
    patch,
    path = "/api/v1/notifications/{notification_id}/read",
    tag = "social",
    security(("bearer" = [])),
    params(
        ("notification_id" = i64, Path, description = "Notification id"),
    ),
    responses(
        (status = 200, description = "Marked read", body = MessageResponse),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 404, description = "No such notification for this account", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn mark_notification_read(
    State(state): App,
    IdParam(notification_id): IdParam,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<MessageResponse>, ApiError> {
    social_service::mark_read(&state.db, notification_id, user_id).await?;
    Ok(Json(MessageResponse::new("Notification marked as read")))
}

/// `POST /api/v1/blocklist/{blocked_id}` — block an account.
#[utoipa::path(
    post,
    path = "/api/v1/blocklist/{blocked_id}",
    tag = "social",
    security(("bearer" = [])),
    params(
        ("blocked_id" = i64, Path, description = "Blocked id"),
    ),
    responses(
        (status = 200, description = "Blocked", body = MessageResponse),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "Blocking yourself", body = ErrorEnvelope),
    )
)]
pub async fn block_user(
    State(state): App,
    IdParam(blocked_id): IdParam,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<MessageResponse>, ApiError> {
    social_service::block(&state.db, blocked_id, user_id).await?;
    Ok(Json(MessageResponse::new("User blocked")))
}

/// `DELETE /api/v1/blocklist/{blocked_id}` — unblock an account.
#[utoipa::path(
    delete,
    path = "/api/v1/blocklist/{blocked_id}",
    tag = "social",
    security(("bearer" = [])),
    params(
        ("blocked_id" = i64, Path, description = "Blocked id"),
    ),
    responses(
        (status = 200, description = "Unblocked", body = MessageResponse),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn unblock_user(
    State(state): App,
    IdParam(blocked_id): IdParam,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<MessageResponse>, ApiError> {
    social_service::unblock(&state.db, blocked_id, user_id).await?;
    Ok(Json(MessageResponse::new("User unblocked")))
}

/// `GET /api/v1/blocklist` — the ids the caller blocked.
#[utoipa::path(
    get,
    path = "/api/v1/blocklist",
    tag = "social",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Blocked account ids", body = Vec<i64>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
    )
)]
pub async fn list_blocked_users(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<Vec<i64>>, ApiError> {
    Ok(Json(social_service::blocked_ids(&state.db, user_id).await?))
}
