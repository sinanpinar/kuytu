//! The review engine's wire shapes: a review, the case bundle and its parts.
//!
//! Ported from `app/schemas/review.py`; the field names are contract.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use crate::dto::common::iso;
use crate::model::moderation::{NoteRow, ReviewRow};

/// `POST /moderation/reviews`.
#[derive(Debug, Default, Deserialize, ToSchema)]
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
    pub confidence: Option<f64>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    #[schema(value_type = Vec<Object>)]
    pub reasons: Vec<Value>,
    #[serde(default)]
    #[schema(value_type = Vec<Object>)]
    pub checks: Vec<Value>,
    #[serde(default)]
    pub uncertainty_reason: Option<String>,
    #[serde(default)]
    pub error_detail: Option<String>,
    #[serde(default)]
    pub workflow_execution_id: Option<String>,
}

fn default_priority() -> String {
    "normal".to_owned()
}

/// One reason a review recorded. `validate_reasons` normalises every entry to these keys.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReviewReasonDto {
    pub code: String,
    pub severity: String,
    pub evidence_excerpt: String,
}

/// One check a review ran. `validate_checks` normalises every entry to these keys.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReviewCheckDto {
    pub name: String,
    pub result: String,
    pub detail: String,
}

/// One recorded review.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReviewDto {
    pub id: i64,
    pub target_type: String,
    pub target_id: i64,
    pub report_kind: Option<String>,
    pub submission_revision: Option<i64>,
    pub source: String,
    pub decision: String,
    pub effective_decision: String,
    pub forced: bool,
    pub forced_flags: Vec<String>,
    pub automated: bool,
    pub applied: bool,
    pub priority: String,
    pub confidence: Option<f64>,
    pub summary: Option<String>,
    #[schema(value_type = Vec<ReviewReasonDto>)]
    pub reasons: Vec<Value>,
    #[schema(value_type = Vec<ReviewCheckDto>)]
    pub checks: Vec<Value>,
    pub uncertainty_reason: Option<String>,
    pub error_detail: Option<String>,
    pub workflow_execution_id: Option<String>,
    pub actor_user_id: Option<i64>,
    pub service_account_id: Option<i64>,
    pub ai_status: Option<String>,
    pub replayed: bool,
    pub created_at: String,
}

impl ReviewDto {
    /// A stored review, with the caller-supplied view of what it did.
    pub fn from_row(
        row: &ReviewRow,
        effective_decision: Option<&str>,
        forced_flags: &[String],
        applied: bool,
        ai_status: Option<&str>,
        replayed: bool,
    ) -> Self {
        Self {
            id: row.id,
            target_type: row.target_type.clone(),
            target_id: row.target_id,
            report_kind: row.report_kind.clone(),
            submission_revision: row.submission_revision,
            source: row.source.clone(),
            decision: row.decision.clone(),
            effective_decision: effective_decision.unwrap_or(&row.decision).to_owned(),
            forced: !forced_flags.is_empty(),
            forced_flags: forced_flags.to_vec(),
            automated: row.automated,
            applied,
            priority: row.priority.clone(),
            confidence: row
                .confidence
                .as_deref()
                .and_then(|value| value.parse().ok()),
            summary: row.summary.clone(),
            reasons: row.reasons_json(),
            checks: row.checks_json(),
            uncertainty_reason: row.uncertainty_reason.clone(),
            error_detail: row.error_detail.clone(),
            workflow_execution_id: row.workflow_execution_id.clone(),
            actor_user_id: row.actor_user_id,
            service_account_id: row.service_account_id,
            ai_status: ai_status.map(str::to_owned),
            replayed,
            created_at: iso(row.created_at),
        }
    }

    /// A timeline entry: the stored decision is its own effective decision.
    pub fn timeline(row: &ReviewRow) -> Self {
        Self::from_row(row, None, &[], false, None, false)
    }
}

/// The automation state shared by every case.
#[derive(Debug, Serialize, ToSchema)]
pub struct CaseStateDto {
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub resolved_at: Option<String>,
    pub ai_human_agreed: Option<bool>,
}

impl From<crate::repo::case::CaseState> for CaseStateDto {
    fn from(state: crate::repo::case::CaseState) -> Self {
        Self {
            ai_status: state.ai_status,
            priority: state.priority,
            assigned_to_id: state.assigned_to_id,
            resolved_by_id: state.resolved_by_id,
            resolved_at: state.resolved_at.map(|value| value.to_string()),
            ai_human_agreed: state.ai_human_agreed,
        }
    }
}

/// The optional body of a human approve/reject/unpublish.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct DecisionRequest {
    #[serde(default)]
    pub expected_revision: Option<i64>,
    #[serde(default)]
    pub note: Option<String>,
}

/// A chapter as a reviewer reads it: every status, no paywall, real content.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChapterContextItem {
    pub id: i64,
    pub story_id: i64,
    pub title: String,
    pub ordering: i64,
    pub status: String,
    pub word_count: i64,
    pub is_free: bool,
    pub price_coins: i64,
    pub content: String,
    pub content_warning: Option<String>,
    pub published_at: Option<String>,
    pub submitted_at: Option<String>,
    pub submission_revision: i64,
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub reject_reason: Option<String>,
}

impl ChapterContextItem {
    pub fn from_row(row: &crate::model::chapter::ChapterRow) -> Self {
        Self {
            id: row.id,
            story_id: row.story_id,
            title: row.title.clone(),
            ordering: row.ordering,
            status: row.status.clone(),
            word_count: row.word_count,
            is_free: row.is_free,
            price_coins: row.price_coins,
            content: row.content.clone(),
            content_warning: row.content_warning.clone(),
            published_at: crate::dto::common::iso_opt(row.published_at),
            submitted_at: crate::dto::common::iso_opt(row.submitted_at),
            submission_revision: row.submission_revision,
            ai_status: row.ai_status.clone(),
            priority: row.priority.clone(),
            assigned_to_id: row.assigned_to_id,
            reject_reason: row.reject_reason.clone(),
        }
    }
}

/// Counts only — never a username, display name or e-mail.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct AuthorHistory {
    pub stories_total: i64,
    pub stories_published: i64,
    pub stories_rejected: i64,
    pub content_reports: i64,
    pub sanctions: SanctionCounts,
    pub account_age_days: i64,
}

/// Sanction state as the reviewer sees it.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct SanctionCounts {
    pub bans: i64,
    pub suspensions: i64,
    pub shadow_banned: bool,
}

/// The author's declaration, plus whether the address was ever verified.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct AuthorDeclaration {
    pub declared_at: Option<String>,
}

/// One banned term the content hits.
#[derive(Debug, Serialize, ToSchema)]
pub struct BannedTermHit {
    pub term: String,
    pub is_regex: bool,
    pub field: String,
    pub chapter_id: Option<i64>,
    pub excerpt: String,
    pub forced_human: bool,
}

/// `GET /moderation/queue/{story_id}/context`.
#[derive(Debug, Serialize, ToSchema)]
pub struct StoryContextDto {
    #[schema(value_type = Object)]
    pub story: Value,
    pub submission_revision: i64,
    pub automation_mode: String,
    pub case: CaseStateDto,
    pub chapters: Vec<ChapterContextItem>,
    pub author_history: AuthorHistory,
    pub author_declaration: AuthorDeclaration,
    pub banned_term_hits: Vec<BannedTermHit>,
    pub reviews: Vec<ReviewDto>,
    pub notes: Vec<NoteDto>,
}

/// The story a chapter belongs to, as the chapter page needs it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChapterStoryInfo {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub author_id: i64,
    pub category_ids: Vec<i64>,
}

/// `GET /moderation/chapters/{chapter_id}/context`.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChapterContextDto {
    pub chapter: ChapterContextItem,
    pub story: ChapterStoryInfo,
    pub automation_mode: String,
    pub case: CaseStateDto,
    pub author_history: AuthorHistory,
    pub author_declaration: AuthorDeclaration,
    pub banned_term_hits: Vec<BannedTermHit>,
    pub reviews: Vec<ReviewDto>,
    pub notes: Vec<NoteDto>,
}

/// One case note (also used by the queue's context bundle).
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

/// The claim/release answer, matching the Python `AssignResponse`.
#[derive(Debug, Serialize, ToSchema)]
pub struct AssignResponse {
    pub story_id: i64,
    pub assigned_to_id: Option<i64>,
    pub ai_status: String,
    pub priority: String,
}

impl AssignResponse {
    /// Build the payload from a case state; the caller fills `story_id`.
    pub fn from_case(state: crate::dto::review::CaseStateDto) -> Self {
        Self {
            story_id: 0,
            assigned_to_id: state.assigned_to_id,
            ai_status: state.ai_status,
            priority: state.priority,
        }
    }
}

/// `GET /reports/{kind}/{id}` — the report plus its case bundle.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReportCaseDto {
    #[schema(value_type = Object)]
    pub report: Value,
    pub kind: String,
    /// True when the caller is a service key reading a copyright report: the reporter's identity
    /// is None in `report`.
    pub redacted: bool,
    pub case: CaseStateDto,
    pub review: Option<ReviewDto>,
    pub reviews: Vec<ReviewDto>,
    pub notes: Vec<NoteDto>,
}
