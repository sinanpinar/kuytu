//! Story wire shapes.
//!
//! `StoryListDto` is the card the catalog renders; `StoryDto` adds the lifecycle timestamps the
//! studio needs. Field order is the Python order — a reorder is an API change.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::dto::common::{iso, iso_opt};
use crate::model::story::{StoryCategoryRow, StoryRow, StoryTagRow};

/// A category attached to a story.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CategoryRefDto {
    pub id: i64,
    pub name: String,
    pub slug: String,
}

/// A tag attached to a story.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TagRefDto {
    pub id: i64,
    pub name: String,
    pub slug: String,
}

fn category_refs(rows: &[StoryCategoryRow]) -> Vec<CategoryRefDto> {
    rows.iter()
        .map(|row| CategoryRefDto {
            id: row.id,
            name: row.name.clone(),
            slug: row.slug.clone(),
        })
        .collect()
}

fn tag_refs(rows: &[StoryTagRow]) -> Vec<TagRefDto> {
    rows.iter()
        .map(|row| TagRefDto {
            id: row.id,
            name: row.name.clone(),
            slug: row.slug.clone(),
        })
        .collect()
}

/// Public engagement counters for one story, from the two relation tables.
///
/// Reads come from `stories.view_count` (a stored counter); likes and favourites are counted from
/// `story_likes` / `story_favorites` on every read, because those rows are also deleted by account
/// deletion and the e2e purge — a denormalised copy would drift there (ADR-136).
#[derive(Debug, Default, Clone, Copy)]
pub struct StoryCounts {
    pub like_count: i64,
    pub favorite_count: i64,
}

/// One card in the public listing.
#[derive(Debug, Serialize, ToSchema)]
pub struct StoryListDto {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    pub description: Option<String>,
    pub cover_url: Option<String>,
    pub status: String,
    pub word_count: i64,
    /// Surfaced in the list so a card can carry the AI badge without a detail request.
    pub is_ai_generated: bool,
    pub categories: Vec<CategoryRefDto>,
    pub tags: Vec<TagRefDto>,
    pub created_at: String,
    /// Deduplicated reads (one per visitor per day).
    pub view_count: i64,
    pub like_count: i64,
    pub favorite_count: i64,
}

impl StoryListDto {
    pub fn from_row(
        row: &StoryRow,
        categories: &[StoryCategoryRow],
        tags: &[StoryTagRow],
        counts: StoryCounts,
    ) -> Self {
        Self {
            id: row.id,
            author_id: row.author_id,
            title: row.title.clone(),
            description: row.description.clone(),
            cover_url: row.cover_url.clone(),
            status: row.status.clone(),
            word_count: row.word_count,
            is_ai_generated: row.is_ai_generated,
            categories: category_refs(categories),
            tags: tag_refs(tags),
            created_at: iso(row.created_at),
            view_count: row.view_count,
            like_count: counts.like_count,
            favorite_count: counts.favorite_count,
        }
    }
}

/// Story detail.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct StoryDto {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    pub description: Option<String>,
    pub cover_url: Option<String>,
    pub status: String,
    pub word_count: i64,
    pub is_ai_generated: bool,
    pub categories: Vec<CategoryRefDto>,
    pub tags: Vec<TagRefDto>,
    pub author_declaration_at: Option<String>,
    pub submitted_at: Option<String>,
    pub published_at: Option<String>,
    pub rejected_at: Option<String>,
    pub reject_reason: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub submission_revision: i64,
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub resolved_at: Option<String>,
    pub ai_human_agreed: Option<bool>,
    pub view_count: i64,
    pub like_count: i64,
    pub favorite_count: i64,
}

impl StoryDto {
    pub fn from_row(
        row: &StoryRow,
        categories: &[StoryCategoryRow],
        tags: &[StoryTagRow],
        counts: StoryCounts,
    ) -> Self {
        Self {
            id: row.id,
            author_id: row.author_id,
            title: row.title.clone(),
            description: row.description.clone(),
            cover_url: row.cover_url.clone(),
            status: row.status.clone(),
            word_count: row.word_count,
            is_ai_generated: row.is_ai_generated,
            categories: category_refs(categories),
            tags: tag_refs(tags),
            author_declaration_at: iso_opt(row.author_declaration_at),
            submitted_at: iso_opt(row.submitted_at),
            published_at: iso_opt(row.published_at),
            rejected_at: iso_opt(row.rejected_at),
            reject_reason: row.reject_reason.clone(),
            created_at: iso(row.created_at),
            updated_at: iso(row.updated_at),
            submission_revision: row.submission_revision,
            ai_status: row.ai_status.clone(),
            priority: row.priority.clone(),
            assigned_to_id: row.assigned_to_id,
            resolved_by_id: row.resolved_by_id,
            resolved_at: iso_opt(row.resolved_at),
            ai_human_agreed: row.ai_human_agreed,
            view_count: row.view_count,
            like_count: counts.like_count,
            favorite_count: counts.favorite_count,
        }
    }
}

/// `POST /stories` — a new draft.
#[derive(Debug, Deserialize, ToSchema)]
pub struct StoryCreateRequest {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub is_ai_generated: bool,
    /// Up to three; the junction table is the only source of truth.
    #[serde(default)]
    pub category_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub tag_ids: Option<Vec<i64>>,
}

/// The batch lookups the listing needs, keyed by story id.
pub type CategoryMap = HashMap<i64, Vec<StoryCategoryRow>>;
/// The tag counterpart of [`CategoryMap`].
pub type TagMap = HashMap<i64, Vec<StoryTagRow>>;

/// `PATCH /stories/{id}` — every field optional; `None` leaves the column alone.
///
/// The distinction `Some(vec![])` vs `None` on `category_ids`/`tag_ids` is the whole point: an empty
/// list clears the set, an absent field leaves it. `Option<Option<T>>` is not used because a JSON
/// `null` and an absent key are indistinguishable to serde's default `Option` handling — and for
/// these fields they mean the same thing (leave alone).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct StoryUpdateRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub is_ai_generated: Option<bool>,
    #[serde(default)]
    pub category_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub tag_ids: Option<Vec<i64>>,
}

/// `GET /search/stories` result = the same card as the catalog listing.
pub type SearchResults = Vec<StoryListDto>;
