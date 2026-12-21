//! `moderation_cases`: the one owner of a story's, chapter's or report's case state (ADR-047).
//!
//! The six columns used to be duplicated on the three case tables and kept equal by a session
//! hook. They are gone, so this module is the only writer — a feature that wants `ai_status` or
//! `priority` calls [`set_state`], never an `UPDATE` of its own.

use sqlx::{MySql, MySqlPool, Transaction};

use crate::model::case::CaseRow;

/// Give a freshly inserted target a default case row.
///
/// Runs inside the caller's transaction: a chapter and its case are one write, so a rolled-back
/// insert cannot leave a case pointing at nothing. `INSERT IGNORE` keeps it idempotent against the
/// unique `(target_type, target_id)` pair.
pub async fn ensure(
    tx: &mut Transaction<'_, MySql>,
    target_type: &str,
    target_id: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT IGNORE INTO moderation_cases \
         (target_type, target_id, ai_status, priority, created_at, updated_at) \
         VALUES (?, ?, 'unreviewed', 'normal', ?, ?)",
    )
    .bind(target_type)
    .bind(target_id)
    .bind(chrono::Utc::now().naive_utc())
    .bind(chrono::Utc::now().naive_utc())
    .execute(&mut **tx)
    .await
    .map(|_| ())
}

/// The values [`set_state`] accepts. Every field is applied; a caller that wants to leave a column
/// alone reads the row first and passes the current value, which keeps the call honest.
#[derive(Debug)]
pub struct CaseState {
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub resolved_at: Option<chrono::NaiveDateTime>,
    pub ai_human_agreed: Option<bool>,
}

impl CaseState {
    /// The reset every submission performs: back to unreviewed, normal priority, nothing assigned.
    pub fn fresh() -> Self {
        Self {
            ai_status: "unreviewed".to_owned(),
            priority: "normal".to_owned(),
            assigned_to_id: None,
            resolved_by_id: None,
            resolved_at: None,
            ai_human_agreed: None,
        }
    }
}

/// Write a case state, creating the row when a caller reaches it before the insert did.
pub async fn set_state(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    state: &CaseState,
) -> sqlx::Result<()> {
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO moderation_cases \
         (target_type, target_id, ai_status, priority, assigned_to_id, resolved_by_id, \
          resolved_at, ai_human_agreed, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE ai_status = VALUES(ai_status), \
         priority = VALUES(priority), assigned_to_id = VALUES(assigned_to_id), \
         resolved_by_id = VALUES(resolved_by_id), resolved_at = VALUES(resolved_at), \
         ai_human_agreed = VALUES(ai_human_agreed), updated_at = VALUES(updated_at)",
    )
    .bind(target_type)
    .bind(target_id)
    .bind(&state.ai_status)
    .bind(&state.priority)
    .bind(state.assigned_to_id)
    .bind(state.resolved_by_id)
    .bind(state.resolved_at)
    .bind(state.ai_human_agreed)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await
    .map(|_| ())
}

/// The case row of one target, for a reader that needs more than the flattened fields.
pub async fn by_target(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
) -> sqlx::Result<Option<CaseRow>> {
    sqlx::query_as::<_, CaseRow>(
        "SELECT id, target_type, target_id, ai_status, priority, assigned_to_id, \
         resolved_by_id, resolved_at, ai_human_agreed FROM moderation_cases \
         WHERE target_type = ? AND target_id = ?",
    )
    .bind(target_type)
    .bind(target_id)
    .fetch_optional(pool)
    .await
}

/// Read one case, `None` when the target has none yet.
pub async fn load(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
) -> sqlx::Result<Option<CaseState>> {
    sqlx::query_as::<
        _,
        (
            String,
            String,
            Option<i64>,
            Option<i64>,
            Option<chrono::NaiveDateTime>,
            Option<bool>,
        ),
    >(
        "SELECT ai_status, priority, assigned_to_id, resolved_by_id, resolved_at, \
         ai_human_agreed FROM moderation_cases WHERE target_type = ? AND target_id = ?",
    )
    .bind(target_type)
    .bind(target_id)
    .fetch_optional(pool)
    .await
    .map(|row| {
        row.map(
            |(
                ai_status,
                priority,
                assigned_to_id,
                resolved_by_id,
                resolved_at,
                ai_human_agreed,
            )| {
                CaseState {
                    ai_status,
                    priority,
                    assigned_to_id,
                    resolved_by_id,
                    resolved_at,
                    ai_human_agreed,
                }
            },
        )
    })
}
