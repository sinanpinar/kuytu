//! Admin/moderator wire shapes the content wave needs: the audit log, a role change and the banned
//! term list.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::dto::common::{iso, iso_opt};
use crate::repo::audit::AuditRow;
use crate::repo::banned_term::BannedTermRow;

/// One audit entry.
#[derive(Debug, Serialize, ToSchema)]
pub struct AuditLogDto {
    pub id: i64,
    pub actor_id: Option<i64>,
    pub service_account_id: Option<i64>,
    pub action: String,
    pub target_type: String,
    pub target_id: i64,
    #[schema(value_type = Object)]
    pub details: Option<serde_json::Value>,
    pub created_at: String,
}

impl AuditLogDto {
    pub fn from_row(row: &AuditRow) -> Self {
        Self {
            id: row.id,
            actor_id: row.actor_id,
            service_account_id: row.service_account_id,
            action: row.action.clone(),
            target_type: row.target_type.clone(),
            target_id: row.target_id,
            details: row
                .details
                .as_deref()
                .and_then(|raw| serde_json::from_str(raw).ok()),
            created_at: iso(row.created_at),
        }
    }
}

/// `PATCH /admin/users/{id}/role`. The pattern is the schema's, so an unknown role is a 422.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RoleUpdateRequest {
    pub role: String,
}

/// `POST /admin/banned-terms`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct BannedTermCreateRequest {
    pub term: String,
    #[serde(default)]
    pub is_regex: bool,
}

/// One banned term.
#[derive(Debug, Serialize, ToSchema)]
pub struct BannedTermDto {
    pub id: i64,
    pub term: String,
    pub is_regex: bool,
    pub created_by_id: Option<i64>,
    pub created_at: String,
}

impl BannedTermDto {
    pub fn from_row(row: &BannedTermRow) -> Self {
        Self {
            id: row.id,
            term: row.term.clone(),
            is_regex: row.is_regex,
            created_by_id: row.created_by_id,
            created_at: iso(row.created_at),
        }
    }
}

// ── Review queue ───────────────────────────────────────────────────────────

use crate::model::moderation::{NoteRow, ReportRow, ReviewRow};

/// The most recent review of a case, as the queue row summarises it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LatestReviewDto {
    pub id: i64,
    pub decision: String,
    pub effective_decision: String,
    pub confidence: Option<f64>,
    pub priority: String,
    pub created_at: String,
    pub uncertainty_reason: Option<String>,
}

impl LatestReviewDto {
    pub fn from_row(row: &ReviewRow) -> Self {
        Self {
            id: row.id,
            decision: row.decision.clone(),
            effective_decision: if row.decision == "needs_human" {
                "needs_human".to_owned()
            } else {
                row.decision.clone()
            },
            confidence: row.confidence.as_deref().and_then(|v| v.parse().ok()),
            priority: row.priority.clone(),
            created_at: iso(row.created_at),
            uncertainty_reason: None,
        }
    }
}

/// One row of the queue: a story, a chapter or a report case.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct QueueItemDto {
    pub id: i64,
    /// The account behind the row: the author of a story/chapter, the reporter of a report.
    /// `null` for an anonymous copyright notice (F-96).
    pub author_id: Option<i64>,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub word_count: i64,
    pub category_ids: Vec<i64>,
    pub submitted_at: Option<String>,
    pub created_at: String,
    pub author_shadow_banned: bool,
    pub target_type: String,
    pub story_id: Option<i64>,
    pub chapter_id: Option<i64>,
    pub report_id: Option<i64>,
    pub report_kind: Option<String>,
    pub story_title: Option<String>,
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub ai_human_agreed: Option<bool>,
    pub age_hours: Option<f64>,
    pub latest_review: Option<LatestReviewDto>,
}

/// The tab counts over the selected scope.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct QueueCountsDto {
    pub needs_human: i64,
    pub auto_decided: i64,
    pub errors: i64,
    pub unreviewed: i64,
    pub human_resolved: i64,
    pub all: i64,
}

/// The page shape, returned when `include_counts=true`.
#[derive(Debug, Serialize, ToSchema)]
pub struct QueuePageDto {
    pub counts: QueueCountsDto,
    pub items: Vec<QueueItemDto>,
    pub total: i64,
}

/// What `GET /moderation/queue` answers.
///
/// Without `include_counts` the body is a plain list — the shape the older client and the tests
/// read. With it the body is a page, so a tab badge needs no second request. The document has to
/// say both, otherwise a generated client only sees one of the two shapes.
#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum QueueResponseDto {
    Page(QueuePageDto),
    Items(Vec<QueueItemDto>),
}

/// `POST …/reject` and `…/unpublish`: the reason is mandatory and audited.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ReasonRequest {
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub expected_revision: Option<i64>,
}

/// One case note.
#[derive(Debug, Serialize, ToSchema)]
pub struct NoteDto {
    pub id: i64,
    pub target_type: String,
    pub target_id: i64,
    pub report_kind: Option<String>,
    pub kind: String,
    pub body: String,
    pub author_user_id: Option<i64>,
    pub service_account_id: Option<i64>,
    pub created_at: String,
}

impl NoteDto {
    pub fn from_row(row: &NoteRow) -> Self {
        Self {
            id: row.id,
            target_type: row.target_type.clone(),
            target_id: row.target_id,
            report_kind: row.report_kind.clone(),
            kind: row.kind.clone(),
            body: row.body.clone(),
            author_user_id: row.author_user_id,
            service_account_id: row.service_account_id,
            created_at: iso(row.created_at),
        }
    }
}

/// `POST /moderation/notes`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NoteCreateRequest {
    pub target_type: String,
    pub target_id: i64,
    #[serde(default)]
    pub report_kind: Option<String>,
    #[serde(default = "default_note_kind")]
    pub kind: String,
    pub body: String,
}

fn default_note_kind() -> String {
    "note".to_owned()
}

// ── Reports ────────────────────────────────────────────────────────────────

/// `POST /reports/content`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ContentReportCreate {
    pub target_type: String,
    pub target_id: i64,
    pub policy_clause: String,
    pub reason: String,
}

/// `POST /reports/copyright`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CopyrightReportCreate {
    pub target_type: String,
    pub target_id: i64,
    pub full_name: String,
    pub contact_email: String,
    pub copyright_work: String,
    pub description: String,
    pub good_faith_statement: String,
    pub signature: String,
}

/// `POST /reports/error`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ErrorReportCreate {
    pub story_id: i64,
    pub chapter_id: i64,
    pub report_type: String,
    pub description: String,
}

/// One report of any kind; a field is `null` when the kind does not use it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReportDto {
    pub id: i64,
    /// `null` for an anonymous copyright notice (F-96).
    pub reporter_id: Option<i64>,
    pub target_type: String,
    pub target_id: i64,
    pub policy_clause: Option<String>,
    pub reason: Option<String>,
    pub full_name: Option<String>,
    pub contact_email: Option<String>,
    pub copyright_work: Option<String>,
    pub description: Option<String>,
    pub good_faith_statement: Option<String>,
    pub signature: Option<String>,
    pub story_id: Option<i64>,
    pub chapter_id: Option<i64>,
    pub report_type: Option<String>,
    pub status: String,
    pub resolution_note: Option<String>,
    pub handled_by_id: Option<i64>,
    pub resolved_at: Option<String>,
    pub created_at: String,
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub ai_human_agreed: Option<bool>,
    /// The newest review of this report, for the queue badge.
    pub latest_review: Option<LatestReviewDto>,
}

impl ReportDto {
    /// Build the wire shape. `chapter_id` is the target for an error report only (the column does
    /// not exist on `reports`; the API derives it from `target_id`).
    pub fn from_row(row: &ReportRow) -> Self {
        Self {
            id: row.id,
            reporter_id: row.reporter_id,
            target_type: row.target_type.clone(),
            target_id: row.target_id,
            policy_clause: row.policy_clause.clone(),
            reason: row.reason.clone(),
            full_name: row.full_name.clone(),
            contact_email: row.contact_email.clone(),
            copyright_work: row.copyright_work.clone(),
            description: row.description.clone(),
            good_faith_statement: row.good_faith_statement.clone(),
            signature: row.signature.clone(),
            story_id: row.story_id,
            chapter_id: if row.kind == "error" {
                Some(row.target_id)
            } else {
                None
            },
            report_type: row.report_type.clone(),
            status: row.status.clone(),
            resolution_note: row.resolution_note.clone(),
            handled_by_id: row.resolved_by_id,
            resolved_at: iso_opt(row.resolved_at),
            created_at: iso(row.created_at),
            ai_status: row.ai_status.clone(),
            priority: row.priority.clone(),
            assigned_to_id: row.assigned_to_id,
            resolved_by_id: row.resolved_by_id,
            ai_human_agreed: row.ai_human_agreed,
            latest_review: None,
        }
    }
}

/// `PATCH /reports/{kind}/{id}` — every field optional so automation can set one axis.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ReportUpdate {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub resolution_note: Option<String>,
    #[serde(default)]
    pub ai_status: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub assigned_to_id: Option<i64>,
}

// ── Sanctions ──────────────────────────────────────────────────────────────

/// `POST /admin/users/{id}/ban` and `…/shadow-ban`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct SanctionReasonRequest {
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

/// `POST /admin/users/{id}/suspend`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SuspendRequest {
    pub reason: String,
    pub until: String,
}

/// What a sanction changed.
#[derive(Debug, Serialize, ToSchema)]
pub struct SanctionDto {
    pub user_id: i64,
    pub action: String,
    pub is_active: bool,
    pub is_shadow_banned: bool,
    pub suspended_until: Option<String>,
    pub banned_at: Option<String>,
    pub ban_reason: Option<String>,
}

/// `POST /moderation/reviews` — one recorded review decision.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ReviewCreateRequest {
    pub target_type: String,
    pub target_id: i64,
    #[serde(default)]
    pub report_kind: Option<String>,
    #[serde(default)]
    pub submission_revision: Option<i64>,
    pub source: String,
    pub decision: String,
    #[serde(default = "default_priority")]
    pub priority: String,
    #[serde(default)]
    pub automated: bool,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub uncertainty_reason: Option<String>,
    #[serde(default)]
    pub error_detail: Option<String>,
}

fn default_priority() -> String {
    "normal".to_owned()
}

/// The review as the API returns it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReviewDto {
    pub id: i64,
    pub target_type: String,
    pub target_id: i64,
    pub report_kind: Option<String>,
    pub submission_revision: Option<i64>,
    pub source: String,
    pub decision: String,
    pub automated: bool,
    pub priority: String,
    pub confidence: Option<f64>,
    pub summary: Option<String>,
    pub actor_user_id: Option<i64>,
    pub service_account_id: Option<i64>,
    pub replayed: bool,
    pub created_at: String,
}

impl ReviewDto {
    pub fn from_row(row: &ReviewRow) -> Self {
        Self {
            id: row.id,
            target_type: row.target_type.clone(),
            target_id: row.target_id,
            report_kind: row.report_kind.clone(),
            submission_revision: row.submission_revision,
            source: row.source.clone(),
            decision: row.decision.clone(),
            automated: row.automated,
            priority: row.priority.clone(),
            confidence: row.confidence.as_deref().and_then(|v| v.parse().ok()),
            summary: row.summary.clone(),
            actor_user_id: row.actor_user_id,
            service_account_id: row.service_account_id,
            replayed: false,
            created_at: iso(row.created_at),
        }
    }
}
