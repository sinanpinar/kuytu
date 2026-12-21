//! `/api/v1/search/stories` — the dedicated search endpoint (F-23's discovery page).
//!
//! The catalog listing accepts the same `q`, so this endpoint is a narrow alias: the search page
//! requires a query, which is what keeps an empty search from scanning the whole table.

use axum::Json;
use axum::extract::{Query, State};
use kuytu_core::error::ApiError;

use crate::dto::common::ErrorEnvelope;
use crate::dto::story::StoryListDto;
use crate::extract::settings::Settings;
use crate::repo::story::StoryFilters;
use crate::routes::App;
use crate::service::pagination::{Pagination, RawPagination};
use crate::service::story as story_service;

/// The search query, parsed from raw pairs so `category` may repeat.
#[derive(Debug, Default)]
pub struct SearchQuery {
    pub page: RawPagination,
    pub q: Option<String>,
    pub category: Vec<String>,
    pub categories: Option<String>,
}

impl SearchQuery {
    /// Split the raw query string into the fields search understands.
    pub fn parse(pairs: Vec<(String, String)>) -> Self {
        let mut query = Self::default();
        for (key, value) in pairs {
            match key.as_str() {
                "skip" => query.page.skip = Some(value),
                "limit" => query.page.limit = Some(value),
                "q" => query.q = Some(value),
                "category" => query.category.push(value),
                "categories" => query.categories = Some(value),
                _ => {}
            }
        }
        query
    }
}

/// `GET /api/v1/search/stories` — full-text search across published stories.
#[utoipa::path(
    get,
    path = "/api/v1/search/stories",
    tag = "content",
    params(
        ("q" = String, Query, description = "Search text (1-200 characters)"),
        ("category" = Option<String>, Query, description = "Category id (repeatable in Python)"),
        ("categories" = Option<String>, Query, description = "Comma-separated category ids"),
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (bounded by the configured maximum)"),
    ),
    responses(
        (status = 200, description = "Matching published stories", body = Vec<StoryListDto>),
        (status = 422, description = "The query is missing or a bound was violated", body = ErrorEnvelope),
    )
)]
pub async fn search_stories(
    State(state): App,
    Query(pairs): Query<Vec<(String, String)>>,
    Settings(settings): Settings,
) -> Result<Json<Vec<StoryListDto>>, ApiError> {
    let query = SearchQuery::parse(pairs);
    let raw = query.q.as_deref().unwrap_or("").trim();
    if raw.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("q"),
        );
    }
    if raw.chars().count() > 200 {
        return Err(
            ApiError::validation("String should have at most 200 characters").with_field("q"),
        );
    }

    let page = Pagination::from_query(&query.page, &settings, None)?;

    let mut category_ids: Vec<i64> = Vec::new();
    let compact_parts = query
        .categories
        .as_deref()
        .into_iter()
        .flat_map(|value| value.split(','));
    for part in query
        .category
        .iter()
        .map(String::as_str)
        .chain(compact_parts)
    {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let id: i64 = part.parse().map_err(|_| {
            ApiError::validation(
                "Input should be a valid integer, unable to parse string as an integer",
            )
            .with_field("category")
        })?;
        if !category_ids.contains(&id) {
            category_ids.push(id);
        }
    }

    let filters = StoryFilters {
        query: Some(raw.to_owned()),
        category_ids,
        tag_slugs: Vec::new(),
        sort: "newest".to_owned(),
    };
    let (items, _total) =
        story_service::list_published(&state.db, &filters, page.skip, page.limit).await?;
    Ok(Json(items))
}
