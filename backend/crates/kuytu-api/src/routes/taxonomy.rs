//! `/api/v1/categories` and `/api/v1/tags` — public read-only catalog.

use axum::Json;
use axum::extract::Query;
use axum::extract::State;
use kuytu_core::error::ApiError;

use crate::dto::common::ErrorEnvelope;
use crate::dto::taxonomy::{CategoryDto, TagDto};
use crate::extract::settings::Settings;
use crate::routes::{App, IdParam};
use crate::service::pagination::{Pagination, RawPagination};
use crate::service::taxonomy as taxonomy_service;

/// The catalog lists page by 100 by default, the ceiling the Python routers pass explicitly.
const CATALOG_DEFAULT_LIMIT: Option<u64> = Some(100);

/// `GET /api/v1/categories` — active categories.
#[utoipa::path(
    get,
    path = "/api/v1/categories",
    tag = "content",
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (bounded by the configured maximum)"),
    ),
    responses(
        (status = 200, description = "Active categories", body = Vec<CategoryDto>),
        (status = 422, description = "A pagination bound was violated", body = ErrorEnvelope),
    )
)]
pub async fn list_categories(
    State(state): App,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<Json<Vec<CategoryDto>>, ApiError> {
    let page = Pagination::from_query(&raw, &settings, CATALOG_DEFAULT_LIMIT)?;
    Ok(Json(
        taxonomy_service::list_categories(&state.db, page).await?,
    ))
}

/// `GET /api/v1/categories/{category_id}`.
#[utoipa::path(
    get,
    path = "/api/v1/categories/{category_id}",
    tag = "content",
    params(("category_id" = i64, Path, description = "Category id")),
    responses(
        (status = 200, description = "The category", body = CategoryDto),
        (status = 404, description = "No such category", body = ErrorEnvelope),
        (status = 422, description = "The id is not an integer", body = ErrorEnvelope),
    )
)]
pub async fn get_category(
    State(state): App,
    IdParam(category_id): IdParam,
) -> Result<Json<CategoryDto>, ApiError> {
    Ok(Json(
        taxonomy_service::category_by_id(&state.db, category_id).await?,
    ))
}

/// `GET /api/v1/tags` — active tags.
#[utoipa::path(
    get,
    path = "/api/v1/tags",
    tag = "content",
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (bounded by the configured maximum)"),
    ),
    responses(
        (status = 200, description = "Active tags", body = Vec<TagDto>),
        (status = 422, description = "A pagination bound was violated", body = ErrorEnvelope),
    )
)]
pub async fn list_tags(
    State(state): App,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<Json<Vec<TagDto>>, ApiError> {
    let page = Pagination::from_query(&raw, &settings, CATALOG_DEFAULT_LIMIT)?;
    Ok(Json(taxonomy_service::list_tags(&state.db, page).await?))
}

/// `GET /api/v1/tags/{tag_id}`.
#[utoipa::path(
    get,
    path = "/api/v1/tags/{tag_id}",
    tag = "content",
    params(("tag_id" = i64, Path, description = "Tag id")),
    responses(
        (status = 200, description = "The tag", body = TagDto),
        (status = 404, description = "No such tag", body = ErrorEnvelope),
        (status = 422, description = "The id is not an integer", body = ErrorEnvelope),
    )
)]
pub async fn get_tag(
    State(state): App,
    IdParam(tag_id): IdParam,
) -> Result<Json<TagDto>, ApiError> {
    Ok(Json(taxonomy_service::tag_by_id(&state.db, tag_id).await?))
}
