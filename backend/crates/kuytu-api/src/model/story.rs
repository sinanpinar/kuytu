//! The `stories` row, its two junction tables, and the case-state fields it carries.
//!
//! The six case columns live in `moderation_cases` (ADR-047), not on `stories`. Every read here
//! therefore `LEFT JOIN`s that table and `COALESCE`s the defaults, so a story that predates its
//! case row still answers `unreviewed` / `normal` instead of null.

use chrono::NaiveDateTime;
use sqlx::FromRow;

/// One story, with its case state flattened in.
#[derive(Debug, Clone, FromRow)]
pub struct StoryRow {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    pub description: Option<String>,
    pub cover_url: Option<String>,
    pub status: String,
    pub word_count: i64,
    /// Deduplicated reads (`service::views`); the counter behind the `most_read` order (ADR-136).
    pub view_count: i64,
    pub is_ai_generated: bool,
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

impl StoryRow {
    /// The `SELECT` list every query in this module shares.
    ///
    /// `stories` must be aliased `s` and the case table joined as `mc`; carrying the aliases here
    /// means a forgotten join is a compile error in this module, not a runtime surprise.
    pub const COLUMNS: &'static str = "s.id, s.author_id, s.title, s.description, s.cover_url, \
        s.status, s.word_count, s.view_count, s.is_ai_generated, s.author_declaration_at, \
        s.submitted_at, s.published_at, s.rejected_at, s.reject_reason, s.submission_revision, \
        s.created_at, s.updated_at, s.deleted_at, \
        COALESCE(mc.ai_status, 'unreviewed') AS ai_status, \
        COALESCE(mc.priority, 'normal') AS priority, \
        mc.assigned_to_id, mc.resolved_by_id, mc.resolved_at, mc.ai_human_agreed";

    /// The join that supplies the case state. A story without a case row still appears.
    pub const CASE_JOIN: &'static str =
        " LEFT JOIN moderation_cases mc ON mc.target_type = 'story' AND mc.target_id = s.id";
}

/// A category attached to a story (the junction row, flattened).
#[derive(Debug, Clone, FromRow)]
pub struct StoryCategoryRow {
    pub story_id: i64,
    pub id: i64,
    pub name: String,
    pub slug: String,
}

/// A tag attached to a story.
#[derive(Debug, Clone, FromRow)]
pub struct StoryTagRow {
    pub story_id: i64,
    pub id: i64,
    pub name: String,
    pub slug: String,
}
