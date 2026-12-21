//! Social rules: likes, favourites, follows, comments, reading progress, notifications, blocklist.
//!
//! Three invariants shape this module:
//!
//! 1. **Social actions target published content only.** A like on a draft, or a comment on a chapter
//!    that is not live, answers 404 — the id must not become a way to probe the review queue.
//! 2. **A personal action needs a session**, and the caller's id comes from the extractor, never from
//!    the body.
//! 3. **Favourites are private.** Only the owner may list their favourites; anyone else answers 403.

use kuytu_core::error::ApiError;
use sqlx::MySqlPool;

use crate::dto::social::{CommentCreateRequest, CommentDto, CommentUpdateRequest, ToggleDto};
use crate::model::social::CommentRow;
use crate::repo::chapter as chapter_repo;
use crate::repo::social as social_repo;
use crate::repo::social::Relation;
use crate::repo::story as story_repo;
use crate::service::validation;

/// Read a live, published story or answer 404.
///
/// Answers the row itself: the comment rules need its `author_id` to enforce a block (ADR-138).
async fn published_story(
    pool: &MySqlPool,
    story_id: i64,
) -> Result<crate::model::story::StoryRow, ApiError> {
    let story = story_repo::get_by_id(pool, story_id)
        .await
        .map_err(ApiError::internal)?;
    match story {
        Some(row) if row.deleted_at.is_none() && row.status == "published" => Ok(row),
        _ => Err(ApiError::not_found("Story")),
    }
}

/// Read a live, published chapter of that story or answer 404.
async fn published_chapter(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
) -> Result<(), ApiError> {
    let chapter = chapter_repo::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?;
    match chapter {
        Some(row)
            if row.deleted_at.is_none()
                && row.story_id == story_id
                && row.status == "published" =>
        {
            Ok(())
        }
        _ => Err(ApiError::not_found("Chapter")),
    }
}

/// Toggle a like and answer the new state plus the counter.
pub async fn toggle_like(
    pool: &MySqlPool,
    story_id: i64,
    user_id: i64,
) -> Result<ToggleDto, ApiError> {
    published_story(pool, story_id).await?;
    let liked = social_repo::toggle_story_relation(pool, Relation::Like, story_id, user_id)
        .await
        .map_err(ApiError::internal)?;
    let like_count = social_repo::count_story_relation(pool, Relation::Like, story_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(ToggleDto {
        liked: Some(liked),
        like_count: Some(like_count),
        ..Default::default()
    })
}

/// Toggle a favourite and answer the new state plus the counter.
pub async fn toggle_favorite(
    pool: &MySqlPool,
    story_id: i64,
    user_id: i64,
) -> Result<ToggleDto, ApiError> {
    published_story(pool, story_id).await?;
    let favorited = social_repo::toggle_story_relation(pool, Relation::Favorite, story_id, user_id)
        .await
        .map_err(ApiError::internal)?;
    let favorite_count = social_repo::count_story_relation(pool, Relation::Favorite, story_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(ToggleDto {
        favorited: Some(favorited),
        favorite_count: Some(favorite_count),
        ..Default::default()
    })
}

/// The story ids one account favourited (owner only).
pub async fn favorite_story_ids(
    pool: &MySqlPool,
    user_id: i64,
    caller_id: i64,
    skip: u64,
    limit: u64,
) -> Result<Vec<i64>, ApiError> {
    if caller_id != user_id {
        return Err(ApiError::forbidden("You can only list your own favourites"));
    }
    social_repo::favorite_story_ids(pool, user_id, skip, limit)
        .await
        .map_err(ApiError::internal)
}

/// Toggle a follow; following yourself is a validation error, not a silent no-op.
///
/// A block between the two accounts, in either direction, refuses the follow: the blocked-users
/// page promises "Blocked users cannot comment on your work or follow you" (ADR-138).
pub async fn toggle_follow(
    pool: &MySqlPool,
    following_id: i64,
    user_id: i64,
) -> Result<ToggleDto, ApiError> {
    if following_id == user_id {
        return Err(ApiError::validation("You cannot follow yourself"));
    }
    crate::service::user::ensure_exists(pool, following_id).await?;
    if social_repo::blocked_between(pool, user_id, following_id)
        .await
        .map_err(ApiError::internal)?
    {
        return Err(ApiError::forbidden("You cannot follow this account"));
    }
    let followed = social_repo::toggle_follow(pool, user_id, following_id)
        .await
        .map_err(ApiError::internal)?;
    let follower_count = social_repo::follower_count(pool, following_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(ToggleDto {
        followed: Some(followed),
        follower_count: Some(follower_count),
        ..Default::default()
    })
}

/// The story page's social island: viewer flags plus the public counters, in one round-trip.
///
/// Without this the buttons could only learn their state from a mutation response, so a reload
/// reset them to neutral and the counters jumped from `null` to a number on the first click (G-13).
pub async fn story_social_state(
    pool: &MySqlPool,
    story_id: i64,
    viewer: Option<i64>,
) -> Result<crate::dto::social::SocialStateDto, ApiError> {
    published_story(pool, story_id).await?;
    let story = story_repo::get_by_id(pool, story_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Story"))?;

    let like_count = social_repo::count_story_relation(pool, Relation::Like, story_id)
        .await
        .map_err(ApiError::internal)?;
    let favorite_count = social_repo::count_story_relation(pool, Relation::Favorite, story_id)
        .await
        .map_err(ApiError::internal)?;
    let (followed, follower_count) = follow_state(pool, story.author_id, viewer).await?;
    let following_count = social_repo::following_count(pool, story.author_id)
        .await
        .map_err(ApiError::internal)?;

    let (liked, favorited) = match viewer {
        Some(user_id) => (
            social_repo::has_story_relation(pool, Relation::Like, story_id, user_id)
                .await
                .map_err(ApiError::internal)?,
            social_repo::has_story_relation(pool, Relation::Favorite, story_id, user_id)
                .await
                .map_err(ApiError::internal)?,
        ),
        None => (false, false),
    };

    Ok(crate::dto::social::SocialStateDto {
        liked,
        like_count,
        favorited,
        favorite_count,
        followed,
        follower_count,
        following_count,
    })
}

/// The follow flag of one viewer plus the public follower count.
///
/// Self-follow cannot exist, so the profile owner never sees themselves as "following".
async fn follow_state(
    pool: &MySqlPool,
    user_id: i64,
    viewer: Option<i64>,
) -> Result<(bool, i64), ApiError> {
    let followed = match viewer {
        Some(caller) if caller != user_id => social_repo::follows(pool, caller, user_id)
            .await
            .map_err(ApiError::internal)?,
        _ => false,
    };
    let count = social_repo::follower_count(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok((followed, count))
}

/// The author profile's social state: the follow half only, the story fields at their defaults.
pub async fn user_social_state(
    pool: &MySqlPool,
    user_id: i64,
    viewer: Option<i64>,
) -> Result<crate::dto::social::SocialStateDto, ApiError> {
    crate::service::user::ensure_exists(pool, user_id).await?;
    let (followed, follower_count) = follow_state(pool, user_id, viewer).await?;
    let following_count = social_repo::following_count(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(crate::dto::social::SocialStateDto {
        followed,
        follower_count,
        following_count,
        ..Default::default()
    })
}

/// The profiles following an account, newest follow first, plus the total for `X-Total-Count`.
pub async fn followers(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> Result<(Vec<crate::dto::user::UserPublicDto>, i64), ApiError> {
    crate::service::user::ensure_exists(pool, user_id).await?;
    let ids = social_repo::follower_ids(pool, user_id, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = social_repo::follower_count(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok((
        crate::service::user::public_profiles(pool, &ids).await?,
        total,
    ))
}

/// The profiles an account follows, newest follow first, plus the total for `X-Total-Count`.
pub async fn following(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> Result<(Vec<crate::dto::user::UserPublicDto>, i64), ApiError> {
    crate::service::user::ensure_exists(pool, user_id).await?;
    let ids = social_repo::following_ids(pool, user_id, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = social_repo::following_count(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok((
        crate::service::user::public_profiles(pool, &ids).await?,
        total,
    ))
}

/// Add a comment to a published chapter of a published story.
///
/// A block between the commenter and the story's author refuses the write (ADR-138).
pub async fn create_comment(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    author_id: i64,
    body: &CommentCreateRequest,
) -> Result<CommentDto, ApiError> {
    let story = published_story(pool, story_id).await?;
    published_chapter(pool, story_id, chapter_id).await?;
    if story.author_id != author_id
        && social_repo::blocked_between(pool, author_id, story.author_id)
            .await
            .map_err(ApiError::internal)?
    {
        return Err(ApiError::forbidden("You cannot comment on this work"));
    }

    let content = validation::sanitize_multiline(&body.content)
        .map_err(|message| ApiError::validation(message).with_field("content"))?;
    if content.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("content"),
        );
    }
    if content.chars().count() > 5000 {
        return Err(
            ApiError::validation("String should have at most 5000 characters")
                .with_field("content"),
        );
    }
    crate::service::story::check_banned_terms(pool, &content).await?;

    if let Some(parent_id) = body.parent_id {
        let parent = social_repo::comment_by_id(pool, parent_id)
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(|| ApiError::not_found("Parent comment"))?;
        if parent.chapter_id != chapter_id {
            return Err(ApiError::validation(
                "The parent comment belongs to another chapter",
            ));
        }
    }

    let row = social_repo::create_comment(
        pool,
        story_id,
        chapter_id,
        author_id,
        body.parent_id,
        &content,
    )
    .await
    .map_err(ApiError::internal)?;
    let mut decorated = comment_dtos(pool, vec![row]).await?;
    decorated
        .pop()
        .ok_or_else(|| ApiError::internal(sqlx::Error::RowNotFound))
}

/// The comments of a chapter, oldest first, with the total the thread carries.
///
/// Both content checks the write path already makes run here too: a soft-deleted chapter or a
/// story that was unpublished must not keep answering its thread to anyone who knows the ids
/// (ADR-138).
pub async fn list_comments(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    skip: u64,
    limit: u64,
) -> Result<(Vec<CommentDto>, i64), ApiError> {
    published_story(pool, story_id).await?;
    published_chapter(pool, story_id, chapter_id).await?;
    let rows = social_repo::comments_for_chapter(pool, chapter_id, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = social_repo::count_comments_for_chapter(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?;
    Ok((comment_dtos(pool, rows).await?, total))
}

/// Edit an own comment.
pub async fn update_comment(
    pool: &MySqlPool,
    comment_id: i64,
    author_id: i64,
    body: &CommentUpdateRequest,
) -> Result<CommentDto, ApiError> {
    let comment = owned_comment(pool, comment_id, author_id).await?;
    let content = validation::sanitize_multiline(&body.content)
        .map_err(|message| ApiError::validation(message).with_field("content"))?;
    if content.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("content"),
        );
    }
    if content.chars().count() > 5000 {
        return Err(
            ApiError::validation("String should have at most 5000 characters")
                .with_field("content"),
        );
    }
    let updated = social_repo::update_comment(pool, comment.id, &content)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Comment"))?;
    let mut decorated = comment_dtos(pool, vec![updated]).await?;
    decorated
        .pop()
        .ok_or_else(|| ApiError::internal(sqlx::Error::RowNotFound))
}

/// Turn comment rows into wire shapes, resolving every author in one batched read.
///
/// One query for the whole page instead of one per row: a thread of fifty comments must not
/// become fifty joins to `users`. A row whose account cannot be read keeps its `author_id` and
/// answers `null` for the two name fields — the client prints a neutral fallback.
async fn comment_dtos(
    pool: &MySqlPool,
    rows: Vec<CommentRow>,
) -> Result<Vec<CommentDto>, ApiError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut ids: Vec<i64> = Vec::new();
    for row in &rows {
        if !ids.contains(&row.author_id) {
            ids.push(row.author_id);
        }
    }
    let profiles = crate::service::user::public_profiles(pool, &ids).await?;
    let by_id: std::collections::HashMap<i64, crate::dto::user::UserPublicDto> = profiles
        .into_iter()
        .map(|profile| (profile.id, profile))
        .collect();
    Ok(rows
        .iter()
        .map(|row| CommentDto::from_row(row, by_id.get(&row.author_id)))
        .collect())
}

/// Soft-delete an own comment.
pub async fn delete_comment(
    pool: &MySqlPool,
    comment_id: i64,
    author_id: i64,
) -> Result<(), ApiError> {
    let comment = owned_comment(pool, comment_id, author_id).await?;
    social_repo::delete_comment(pool, comment.id)
        .await
        .map_err(ApiError::internal)
}

/// Read a comment that belongs to the caller, or answer 404/403.
async fn owned_comment(
    pool: &MySqlPool,
    comment_id: i64,
    author_id: i64,
) -> Result<CommentRow, ApiError> {
    let comment = social_repo::comment_by_id(pool, comment_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Comment"))?;
    if comment.author_id != author_id {
        return Err(ApiError::forbidden("You can only edit your own comments"));
    }
    Ok(comment)
}

/// Store a reading position; the chapter must be a live, published one of that story.
pub async fn upsert_reading_progress(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    user_id: i64,
    position: i64,
) -> Result<i64, ApiError> {
    if position < 0 {
        return Err(
            ApiError::validation("Input should be greater than or equal to 0")
                .with_field("position"),
        );
    }
    published_chapter(pool, story_id, chapter_id).await?;
    let row = social_repo::upsert_reading_progress(pool, user_id, story_id, chapter_id, position)
        .await
        .map_err(ApiError::internal)?;
    Ok(row.position)
}

/// The caller's notifications, newest first.
pub async fn notifications(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
    unread_only: bool,
) -> Result<Vec<crate::dto::social::NotificationDto>, ApiError> {
    let rows = social_repo::notifications(pool, user_id, skip, limit, unread_only)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows
        .iter()
        .map(crate::dto::social::NotificationDto::from_row)
        .collect())
}

/// The unread badge for the header.
pub async fn unread_count(pool: &MySqlPool, user_id: i64) -> Result<i64, ApiError> {
    social_repo::unread_count(pool, user_id)
        .await
        .map_err(ApiError::internal)
}

/// Mark every unread row read; returns how many changed (0 on a second call).
pub async fn mark_all_read(pool: &MySqlPool, user_id: i64) -> Result<i64, ApiError> {
    let updated = social_repo::mark_all_read(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(updated as i64)
}

/// Mark one notification read. Somebody else's id is a 404, never a hint that it exists.
pub async fn mark_read(
    pool: &MySqlPool,
    notification_id: i64,
    user_id: i64,
) -> Result<(), ApiError> {
    let changed = social_repo::mark_read(pool, notification_id, user_id)
        .await
        .map_err(ApiError::internal)?;
    if changed == 0 {
        return Err(ApiError::not_found("Notification"));
    }
    Ok(())
}

/// Block an account; blocking yourself is a validation error.
pub async fn block(pool: &MySqlPool, blocked_id: i64, user_id: i64) -> Result<(), ApiError> {
    if blocked_id == user_id {
        return Err(ApiError::validation("You cannot block yourself"));
    }
    crate::service::user::ensure_exists(pool, blocked_id).await?;
    social_repo::block(pool, user_id, blocked_id)
        .await
        .map_err(ApiError::internal)
}

/// Remove a block (idempotent).
pub async fn unblock(pool: &MySqlPool, blocked_id: i64, user_id: i64) -> Result<(), ApiError> {
    social_repo::unblock(pool, user_id, blocked_id)
        .await
        .map_err(ApiError::internal)
}

/// Everyone the caller blocked.
pub async fn blocked_ids(pool: &MySqlPool, user_id: i64) -> Result<Vec<i64>, ApiError> {
    social_repo::blocked_ids(pool, user_id)
        .await
        .map_err(ApiError::internal)
}
