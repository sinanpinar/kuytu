//! Social wire shapes: toggles, the social island state, comments, reading progress, notifications
//! and the blocklist.
//!
//! `ToggleDto` keeps the Python shape with every field optional: a like answers `liked` +
//! `like_count` and leaves the rest out, so one struct covers three endpoints without inventing
//! three shapes the frontend does not expect.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::dto::common::iso;
use crate::model::social::{CommentRow, NotificationRow};

/// The answer of a like/favorite/follow toggle.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct ToggleDto {
    pub liked: Option<bool>,
    pub like_count: Option<i64>,
    pub favorited: Option<bool>,
    pub favorite_count: Option<i64>,
    pub followed: Option<bool>,
    pub follower_count: Option<i64>,
}

/// Viewer state plus the public counters for every social action on one page.
///
/// The counters are public (an anonymous visitor sees how many readers liked a story); the flags are
/// personal and therefore never cached. `following_count` is how many accounts the profile's owner
/// follows — the second half of the follower pair the author page shows (ADR-137).
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct SocialStateDto {
    pub liked: bool,
    pub like_count: i64,
    pub favorited: bool,
    pub favorite_count: i64,
    pub followed: bool,
    pub follower_count: i64,
    pub following_count: i64,
}

/// `POST …/comments`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CommentCreateRequest {
    pub content: String,
    #[serde(default)]
    pub parent_id: Option<i64>,
}

/// `PATCH /comments/{id}`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CommentUpdateRequest {
    pub content: String,
}

/// One comment.
///
/// `author_username` and `author_display_name` are resolved from the account behind
/// `author_id` in one batched read (ADR-138): a thread that names its readers is what a comment
/// section looks like, and `#1234` is not a name. Both are `None` when the row no longer names a
/// live account (a hard-deleted one takes its comments with it, so this is the belt to that
/// braces).
#[derive(Debug, Serialize, ToSchema)]
pub struct CommentDto {
    pub id: i64,
    pub story_id: i64,
    pub chapter_id: i64,
    pub author_id: i64,
    pub parent_id: Option<i64>,
    pub content: String,
    pub is_edited: bool,
    pub created_at: String,
    pub author_username: Option<String>,
    pub author_display_name: Option<String>,
}

impl CommentDto {
    pub fn from_row(row: &CommentRow, author: Option<&crate::dto::user::UserPublicDto>) -> Self {
        Self {
            id: row.id,
            story_id: row.story_id,
            chapter_id: row.chapter_id,
            author_id: row.author_id,
            parent_id: row.parent_id,
            content: row.content.clone(),
            is_edited: row.is_edited,
            created_at: iso(row.created_at),
            author_username: author.map(|profile| profile.username.clone()),
            author_display_name: author.and_then(|profile| profile.display_name.clone()),
        }
    }
}

/// `PATCH /reading-progress/{story}/{chapter}`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ReadingProgressRequest {
    pub position: i64,
}

/// The stored position.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReadingProgressDto {
    pub position: i64,
}

/// One notification.
#[derive(Debug, Serialize, ToSchema)]
pub struct NotificationDto {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub actor_id: Option<i64>,
    pub story_id: Option<i64>,
    pub chapter_id: Option<i64>,
    pub comment_id: Option<i64>,
    /// Free-form detail (reason, coins, title…); the shape follows the notification type.
    #[schema(value_type = Object)]
    pub payload: Option<serde_json::Value>,
    pub is_read: bool,
    pub created_at: String,
}

impl NotificationDto {
    pub fn from_row(row: &NotificationRow) -> Self {
        Self {
            id: row.id,
            kind: row.kind.clone(),
            actor_id: row.actor_id,
            story_id: row.story_id,
            chapter_id: row.chapter_id,
            comment_id: row.comment_id,
            payload: row
                .payload
                .as_deref()
                .and_then(|raw| serde_json::from_str(raw).ok()),
            is_read: row.is_read,
            created_at: iso(row.created_at),
        }
    }
}

/// The header badge.
#[derive(Debug, Serialize, ToSchema)]
pub struct UnreadCountDto {
    pub count: i64,
}

/// How many rows a bulk mark actually flipped.
#[derive(Debug, Serialize, ToSchema)]
pub struct MarkAllReadDto {
    pub updated: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::user::UserPublicDto;
    use chrono::{NaiveDate, NaiveDateTime};

    fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .and_then(|date| date.and_hms_opt(hour, minute, second))
            .expect("valid timestamp")
    }

    fn comment_row() -> CommentRow {
        CommentRow {
            id: 7,
            story_id: 3,
            chapter_id: 9,
            author_id: 42,
            parent_id: Some(5),
            content: "Loved it".to_owned(),
            is_edited: true,
            created_at: at(2026, 12, 17, 9, 25, 0),
            deleted_at: None,
        }
    }

    fn profile(display_name: Option<&str>) -> UserPublicDto {
        UserPublicDto {
            id: 42,
            username: "reader_42".to_owned(),
            display_name: display_name.map(str::to_owned),
            biography: None,
            role: "user".to_owned(),
            created_at: "2026-01-01T00:00:00".to_owned(),
        }
    }

    #[test]
    fn a_comment_names_its_reader_when_the_account_is_known() {
        let dto = CommentDto::from_row(&comment_row(), Some(&profile(Some("Nora"))));
        assert_eq!(dto.author_id, 42);
        assert_eq!(dto.author_username.as_deref(), Some("reader_42"));
        assert_eq!(dto.author_display_name.as_deref(), Some("Nora"));
        assert_eq!(dto.parent_id, Some(5));
        assert!(dto.is_edited);
        assert_eq!(dto.created_at, "2026-12-17T09:25:00");
    }

    #[test]
    fn a_comment_without_a_display_name_keeps_only_the_handle() {
        let dto = CommentDto::from_row(&comment_row(), Some(&profile(None)));
        assert_eq!(dto.author_username.as_deref(), Some("reader_42"));
        assert_eq!(dto.author_display_name, None);
    }

    #[test]
    fn a_comment_whose_account_is_gone_keeps_its_id_and_leaves_the_names_empty() {
        // The UI prints a neutral fallback for this shape instead of a reader id (ADR-138).
        let dto = CommentDto::from_row(&comment_row(), None);
        assert_eq!(dto.author_id, 42);
        assert_eq!(dto.author_username, None);
        assert_eq!(dto.author_display_name, None);
    }

    fn notification_row(payload: Option<&str>) -> NotificationRow {
        NotificationRow {
            id: 11,
            kind: "comment_reply".to_owned(),
            actor_id: Some(42),
            story_id: Some(3),
            chapter_id: Some(9),
            comment_id: Some(7),
            payload: payload.map(str::to_owned),
            is_read: false,
            created_at: at(2026, 12, 17, 10, 0, 0),
        }
    }

    #[test]
    fn a_notification_payload_travels_as_parsed_json() {
        let dto = NotificationDto::from_row(&notification_row(Some("{\"title\":\"Dune\"}")));
        assert_eq!(dto.kind, "comment_reply");
        assert_eq!(dto.payload, Some(serde_json::json!({ "title": "Dune" })));
        assert_eq!(dto.created_at, "2026-12-17T10:00:00");
    }

    #[test]
    fn a_notification_without_a_usable_payload_answers_null() {
        assert_eq!(
            NotificationDto::from_row(&notification_row(None)).payload,
            None
        );
        assert_eq!(
            NotificationDto::from_row(&notification_row(Some("not json"))).payload,
            None
        );
    }
}
