//! One `moderation_cases` row.

use chrono::NaiveDateTime;
use sqlx::FromRow;

/// The case state of a story, chapter or report.
#[derive(Debug, Clone, FromRow)]
pub struct CaseRow {
    pub id: i64,
    pub target_type: String,
    pub target_id: i64,
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub resolved_at: Option<NaiveDateTime>,
    pub ai_human_agreed: Option<bool>,
}
