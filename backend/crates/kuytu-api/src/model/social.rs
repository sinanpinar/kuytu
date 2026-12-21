//! The social rows: comments and notifications.
//!
//! Likes, favourites, follows and blocks never travel as rows — the endpoints answer counters and
//! flags, so the repositories keep only the queries for those. `reading_progress` has one row per
//! `(user, chapter)`, which is the unique pair the schema already declares.

use chrono::NaiveDateTime;
use sqlx::FromRow;

/// One comment.
#[derive(Debug, Clone, FromRow)]
pub struct CommentRow {
    pub id: i64,
    pub story_id: i64,
    pub chapter_id: i64,
    pub author_id: i64,
    pub parent_id: Option<i64>,
    pub content: String,
    pub is_edited: bool,
    pub created_at: NaiveDateTime,
    pub deleted_at: Option<NaiveDateTime>,
}

impl CommentRow {
    /// The column list every query in this module shares.
    pub const COLUMNS: &'static str = "id, story_id, chapter_id, author_id, parent_id, content, \
        is_edited, created_at, deleted_at";
}

/// One notification. The wire field is `type`, which is a Rust keyword, so the column is renamed.
#[derive(Debug, Clone, FromRow)]
pub struct NotificationRow {
    pub id: i64,
    #[sqlx(rename = "type")]
    pub kind: String,
    pub actor_id: Option<i64>,
    pub story_id: Option<i64>,
    pub chapter_id: Option<i64>,
    pub comment_id: Option<i64>,
    pub payload: Option<String>,
    pub is_read: bool,
    pub created_at: NaiveDateTime,
}

/// The stored reading position of one chapter.
#[derive(Debug, Clone, FromRow)]
pub struct ReadingProgressRow {
    pub id: i64,
    pub user_id: i64,
    pub story_id: i64,
    pub chapter_id: i64,
    pub position: i64,
}
