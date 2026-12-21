//! The `chapters` row (with its case state) and the persistent autosave.

use chrono::NaiveDateTime;
use sqlx::FromRow;

/// One chapter, with its case state flattened in.
#[derive(Debug, Clone, FromRow)]
pub struct ChapterRow {
    pub id: i64,
    pub story_id: i64,
    pub title: String,
    pub content: String,
    pub content_warning: Option<String>,
    pub ordering: i64,
    pub word_count: i64,
    pub status: String,
    pub is_free: bool,
    pub price_coins: i64,
    pub author_declaration_at: Option<NaiveDateTime>,
    pub submitted_at: Option<NaiveDateTime>,
    pub published_at: Option<NaiveDateTime>,
    pub rejected_at: Option<NaiveDateTime>,
    pub reject_reason: Option<String>,
    pub submission_revision: i64,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub deleted_at: Option<NaiveDateTime>,
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub resolved_at: Option<NaiveDateTime>,
    pub ai_human_agreed: Option<bool>,
}

impl ChapterRow {
    /// The `SELECT` list every query in this module shares (`chapters` aliased `c`).
    pub const COLUMNS: &'static str = "c.id, c.story_id, c.title, c.content, c.content_warning, \
        c.ordering, c.word_count, c.status, c.is_free, c.price_coins, c.author_declaration_at, \
        c.submitted_at, c.published_at, c.rejected_at, c.reject_reason, c.submission_revision, \
        c.created_at, c.updated_at, c.deleted_at, \
        COALESCE(mc.ai_status, 'unreviewed') AS ai_status, \
        COALESCE(mc.priority, 'normal') AS priority, \
        mc.assigned_to_id, mc.resolved_by_id, mc.resolved_at, mc.ai_human_agreed";

    /// The case-state join; a chapter without a case row still appears.
    pub const CASE_JOIN: &'static str =
        " LEFT JOIN moderation_cases mc ON mc.target_type = 'chapter' AND mc.target_id = c.id";
}

/// The single autosave row of a chapter.
#[derive(Debug, Clone, FromRow)]
pub struct AutosaveRow {
    pub chapter_id: i64,
    pub content: String,
    pub version: i64,
    pub updated_at: NaiveDateTime,
}
