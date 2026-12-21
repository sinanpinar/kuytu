//! Taxonomy wire shapes (categories and tags).

use serde::Serialize;
use utoipa::ToSchema;

use crate::dto::common::iso;
use crate::model::taxonomy::{CategoryRow, TagRow};

/// A category as the public catalog sees it.
#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryDto {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub parent_id: Option<i64>,
    pub is_active: bool,
    pub created_at: String,
}

impl CategoryDto {
    pub fn from_row(row: &CategoryRow) -> Self {
        Self {
            id: row.id,
            name: row.name.clone(),
            slug: row.slug.clone(),
            description: row.description.clone(),
            parent_id: row.parent_id,
            is_active: row.is_active,
            created_at: iso(row.created_at),
        }
    }
}

/// A tag as the public catalog sees it.
#[derive(Debug, Serialize, ToSchema)]
pub struct TagDto {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub is_active: bool,
    pub created_at: String,
}

impl TagDto {
    pub fn from_row(row: &TagRow) -> Self {
        Self {
            id: row.id,
            name: row.name.clone(),
            slug: row.slug.clone(),
            is_active: row.is_active,
            created_at: iso(row.created_at),
        }
    }
}

/// The admin category row: the public shape plus `usage_count` (published stories carrying it).
#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryAdminDto {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub parent_id: Option<i64>,
    pub is_active: bool,
    pub created_at: String,
    pub usage_count: i64,
}

impl CategoryAdminDto {
    pub fn from_row(row: &crate::repo::taxonomy::CategoryAdminRow) -> Self {
        Self {
            id: row.id,
            name: row.name.clone(),
            slug: row.slug.clone(),
            description: row.description.clone(),
            parent_id: row.parent_id,
            is_active: row.is_active,
            created_at: iso(row.created_at),
            usage_count: row.usage_count,
        }
    }
}

/// The admin tag row.
#[derive(Debug, Serialize, ToSchema)]
pub struct TagAdminDto {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub is_active: bool,
    pub created_at: String,
    pub usage_count: i64,
}

impl TagAdminDto {
    pub fn from_row(row: &crate::repo::taxonomy::TagAdminRow) -> Self {
        Self {
            id: row.id,
            name: row.name.clone(),
            slug: row.slug.clone(),
            is_active: row.is_active,
            created_at: iso(row.created_at),
            usage_count: row.usage_count,
        }
    }
}

/// `POST /categories`.
#[derive(Debug, serde::Deserialize, ToSchema)]
pub struct CategoryCreateRequest {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub parent_id: Option<i64>,
}

/// `PATCH /categories/{id}`.
#[derive(Debug, Default, serde::Deserialize, ToSchema)]
pub struct CategoryUpdateRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub parent_id: Option<i64>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

/// `POST /tags`.
#[derive(Debug, serde::Deserialize, ToSchema)]
pub struct TagCreateRequest {
    pub name: String,
    pub slug: String,
}

/// `PATCH /tags/{id}`.
#[derive(Debug, Default, serde::Deserialize, ToSchema)]
pub struct TagUpdateRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

/// What one detach changed (ADR-040).
#[derive(Debug, Serialize, ToSchema)]
pub struct TaxonomyDetachDto {
    pub detached_stories: i64,
    pub published_stories: i64,
    pub inactive_stories: i64,
}
