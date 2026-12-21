//! Chapter wire shapes: the reader's view, the studio's table of contents, and the write bodies.
//!
//! Field order follows the Python schema — a reorder is a wire change.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::dto::common::{iso, iso_opt};
use crate::model::chapter::ChapterRow;

/// One chapter with its full text (the reader page and the author's editor).
#[derive(Debug, Serialize, ToSchema)]
pub struct ChapterDto {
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
    pub created_at: String,
    pub updated_at: String,
    pub submission_revision: i64,
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub resolved_at: Option<String>,
    pub ai_human_agreed: Option<bool>,
    pub submitted_at: Option<String>,
    pub published_at: Option<String>,
    pub rejected_at: Option<String>,
    pub reject_reason: Option<String>,
}

impl ChapterDto {
    pub fn from_row(row: &ChapterRow) -> Self {
        Self {
            id: row.id,
            story_id: row.story_id,
            title: row.title.clone(),
            content: row.content.clone(),
            content_warning: row.content_warning.clone(),
            ordering: row.ordering,
            word_count: row.word_count,
            status: row.status.clone(),
            is_free: row.is_free,
            price_coins: row.price_coins,
            created_at: iso(row.created_at),
            updated_at: iso(row.updated_at),
            submission_revision: row.submission_revision,
            ai_status: row.ai_status.clone(),
            priority: row.priority.clone(),
            assigned_to_id: row.assigned_to_id,
            resolved_by_id: row.resolved_by_id,
            resolved_at: iso_opt(row.resolved_at),
            ai_human_agreed: row.ai_human_agreed,
            submitted_at: iso_opt(row.submitted_at),
            published_at: iso_opt(row.published_at),
            rejected_at: iso_opt(row.rejected_at),
            reject_reason: row.reject_reason.clone(),
        }
    }
}

/// One table-of-contents row.
///
/// `content` carries the body only for someone who may see it. Three states, and the client tells
/// them apart without a new field:
///
/// - **present** — the body, for a free chapter, a chapter the caller bought, or any chapter when
///   the caller is the author or staff;
/// - **absent with `is_in_review: true`** — a chapter in review: a placeholder with no text and
///   `word_count = 0`, which keeps the reader's place without showing unreviewed words (B-35);
/// - **absent with `is_in_review: false`** — a paid chapter the caller has not bought. The metadata
///   (title, price, word count) stays so the table of contents can show what it costs; only the
///   body is withheld (ADR-095, B-88).
#[derive(Debug, Serialize, ToSchema)]
pub struct ChapterListDto {
    pub id: i64,
    pub story_id: i64,
    pub title: String,
    pub ordering: i64,
    pub word_count: i64,
    pub status: String,
    pub is_free: bool,
    pub price_coins: i64,
    pub created_at: String,
    pub submission_revision: i64,
    pub ai_status: String,
    pub priority: String,
    pub reject_reason: Option<String>,
    pub is_in_review: bool,
    pub content: Option<String>,
}

impl ChapterListDto {
    /// The author/staff view: the real row, body included.
    pub fn from_row(row: &ChapterRow) -> Self {
        Self {
            id: row.id,
            story_id: row.story_id,
            title: row.title.clone(),
            ordering: row.ordering,
            word_count: row.word_count,
            status: row.status.clone(),
            is_free: row.is_free,
            price_coins: row.price_coins,
            created_at: iso(row.created_at),
            submission_revision: row.submission_revision,
            ai_status: row.ai_status.clone(),
            priority: row.priority.clone(),
            reject_reason: row.reject_reason.clone(),
            is_in_review: false,
            content: Some(row.content.clone()),
        }
    }

    /// The reader view of a chapter that is still in review: a placeholder.
    pub fn placeholder(row: &ChapterRow) -> Self {
        Self {
            word_count: 0,
            is_in_review: true,
            content: None,
            ..Self::from_row(row)
        }
    }

    /// The reader view of a chapter they have not bought: metadata only, no body.
    ///
    /// `content: None` with `is_in_review: false` is how a locked row reads. The alternative —
    /// omitting the row — would hide the price and break the table of contents, and the reader page
    /// never renders the list body anyway (it fetches the chapter itself and shows the paywall on
    /// `402 CHAPTER_LOCKED`).
    pub fn locked(row: &ChapterRow) -> Self {
        Self {
            is_in_review: false,
            content: None,
            ..Self::from_row(row)
        }
    }
}

/// `POST …/chapters`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ChapterCreateRequest {
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub content_warning: Option<String>,
    /// `0` means "append"; anything else is taken as the requested position.
    #[serde(default)]
    pub ordering: i64,
    #[serde(default = "default_true")]
    pub is_free: bool,
    #[serde(default)]
    pub price_coins: i64,
}

fn default_true() -> bool {
    true
}

/// `PATCH …/chapters/{id}`. Every field is optional; omitting one leaves it alone.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ChapterUpdateRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub content_warning: Option<String>,
    #[serde(default)]
    pub ordering: Option<i64>,
    #[serde(default)]
    pub is_free: Option<bool>,
    #[serde(default)]
    pub price_coins: Option<i64>,
}

/// `POST …/autosave`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AutosaveRequest {
    pub content: String,
}

/// The autosave write response.
#[derive(Debug, Serialize, ToSchema)]
pub struct AutosaveSavedDto {
    pub version: i64,
    pub saved_at: String,
}

/// The autosave read response.
#[derive(Debug, Serialize, ToSchema)]
pub struct AutosaveDto {
    pub content: String,
    pub version: i64,
    pub saved_at: String,
}
