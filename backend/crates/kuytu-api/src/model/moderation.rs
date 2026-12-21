//! The moderation rows: the polymorphic `reports` table, case notes and reviews.
//!
//! `reports` holds all three kinds behind a `kind` discriminator (ADR-046), so one struct carries
//! every kind-specific column as `Option`. The lifecycle columns that used to sit on the report
//! itself (`ai_status`, `priority`, …) live in `moderation_cases` and are flattened in by the join.

use chrono::NaiveDateTime;
use sqlx::FromRow;

/// One report of any kind.
#[derive(Debug, Clone, FromRow)]
pub struct ReportRow {
    pub id: i64,
    pub kind: String,
    /// `None` for an anonymous copyright notice (F-96): a rightsholder does not need an account.
    pub reporter_id: Option<i64>,
    pub target_type: String,
    pub target_id: i64,
    pub story_id: Option<i64>,
    pub status: String,
    pub resolution_note: Option<String>,
    // ── content ──
    pub policy_clause: Option<String>,
    pub reason: Option<String>,
    // ── copyright ──
    pub full_name: Option<String>,
    pub contact_email: Option<String>,
    pub copyright_work: Option<String>,
    pub good_faith_statement: Option<String>,
    pub signature: Option<String>,
    // ── error ──
    pub report_type: Option<String>,
    pub description: Option<String>,
    pub created_at: NaiveDateTime,
    // ── case state (from the join) ──
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub resolved_at: Option<NaiveDateTime>,
    pub ai_human_agreed: Option<bool>,
}

impl ReportRow {
    /// The `SELECT` list every report query shares (`reports` aliased `r`).
    pub const COLUMNS: &'static str = "r.id, r.kind, r.reporter_id, r.target_type, r.target_id, \
        r.story_id, r.status, r.resolution_note, r.policy_clause, r.reason, r.full_name, \
        r.contact_email, r.copyright_work, r.good_faith_statement, r.signature, r.report_type, \
        r.description, r.created_at, \
        COALESCE(mc.ai_status, 'unreviewed') AS ai_status, \
        COALESCE(mc.priority, 'normal') AS priority, \
        mc.assigned_to_id, mc.resolved_by_id, mc.resolved_at, mc.ai_human_agreed";

    /// The case-state join; a report without a case row still appears.
    pub const CASE_JOIN: &'static str =
        " LEFT JOIN moderation_cases mc ON mc.target_type = 'report' AND mc.target_id = r.id";
}

/// One note or proposal on a case.
#[derive(Debug, Clone, FromRow)]
pub struct NoteRow {
    pub id: i64,
    pub target_type: String,
    pub target_id: i64,
    pub report_kind: Option<String>,
    pub kind: String,
    pub body: String,
    pub author_user_id: Option<i64>,
    pub service_account_id: Option<i64>,
    pub created_at: NaiveDateTime,
}

/// One review decision an automation run or a human recorded.
#[derive(Debug, Clone, FromRow)]
pub struct ReviewRow {
    pub id: i64,
    pub target_type: String,
    pub target_id: i64,
    pub report_kind: Option<String>,
    pub submission_revision: Option<i64>,
    pub source: String,
    pub decision: String,
    pub automated: bool,
    pub priority: String,
    pub confidence: Option<String>,
    pub summary: Option<String>,
    /// `[{code, severity, evidence_excerpt}]`, cast from `JSON` at the select.
    pub reasons: String,
    /// `[{name, result, detail}]`, cast from `JSON` at the select.
    pub checks: String,
    pub uncertainty_reason: Option<String>,
    pub error_detail: Option<String>,
    pub workflow_execution_id: Option<String>,
    pub actor_user_id: Option<i64>,
    pub service_account_id: Option<i64>,
    pub dedupe_key: String,
    pub created_at: NaiveDateTime,
}

impl ReviewRow {
    /// The `SELECT` list; `confidence` is a `DECIMAL` and every `JSON` column is cast to text,
    /// because sqlx does not decode MySQL JSON into `String` (ADR-063).
    pub const COLUMNS: &'static str = "id, target_type, target_id, report_kind, \
        submission_revision, source, decision, automated, priority, \
        CAST(confidence AS CHAR) AS confidence, summary, \
        CAST(reasons AS CHAR) AS reasons, CAST(checks AS CHAR) AS checks, \
        uncertainty_reason, error_detail, workflow_execution_id, actor_user_id, \
        service_account_id, dedupe_key, created_at";

    /// `reasons` as JSON values.
    pub fn reasons_json(&self) -> Vec<serde_json::Value> {
        serde_json::from_str(&self.reasons).unwrap_or_default()
    }

    /// `checks` as JSON values.
    pub fn checks_json(&self) -> Vec<serde_json::Value> {
        serde_json::from_str(&self.checks).unwrap_or_default()
    }
}

/// The narrative summary a case page shows.
#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct LatestReviewSummary {
    pub decision: String,
    pub revision: i64,
    pub created_at: String,
}
