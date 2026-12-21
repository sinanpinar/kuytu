//! Admin taxonomy: writes, the full lists, and the bulk detach (ADR-037, ADR-040).

use axum::Json;
use axum::extract::{Query, State};
use axum::response::Response;
use kuytu_core::error::ApiError;

use crate::dto::common::ErrorEnvelope;
use crate::dto::taxonomy::{
    CategoryAdminDto, CategoryCreateRequest, CategoryDto, CategoryUpdateRequest, TagAdminDto,
    TagCreateRequest, TagDto, TagUpdateRequest, TaxonomyDetachDto,
};
use crate::extract::admin::Admin;
use crate::extract::settings::Settings;
use crate::routes::{App, Body, IdParam};
use crate::service::pagination::{Pagination, RawPagination};
use crate::service::taxonomy as taxonomy_service;

/// The admin lists' query: pagination plus the whitelisted ordering.
#[derive(Debug, Default, serde::Deserialize)]
pub struct TaxonomyListQuery {
    #[serde(flatten)]
    pub page: RawPagination,
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub order: Option<String>,
}

/// Validate the direction; anything but `asc`/`desc` is the documented 422.
fn direction(order: Option<&str>) -> Result<&str, ApiError> {
    match order {
        None => Ok("asc"),
        Some("asc") => Ok("asc"),
        Some("desc") => Ok("desc"),
        Some(_) => Err(ApiError::validation("Input should be 'asc' or 'desc'").with_field("order")),
    }
}

/// `POST /api/v1/categories` (admin only).
#[utoipa::path(
    post,
    path = "/api/v1/categories",
    tag = "content",
    security(("bearer" = [])),
    request_body = CategoryCreateRequest,
    responses(
        (status = 201, description = "The new category", body = CategoryDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn create_category(
    State(state): App,
    _admin: Admin,
    Body(body): Body<CategoryCreateRequest>,
) -> Result<(http::StatusCode, Json<CategoryDto>), ApiError> {
    let category = taxonomy_service::create_category(&state.db, &body).await?;
    Ok((http::StatusCode::CREATED, Json(category)))
}

/// `PATCH /api/v1/categories/{category_id}` (admin only).
#[utoipa::path(
    patch,
    path = "/api/v1/categories/{category_id}",
    tag = "content",
    security(("bearer" = [])),
    request_body = CategoryUpdateRequest,
    params(
        ("category_id" = i64, Path, description = "Category id"),
    ),
    responses(
        (status = 200, description = "The updated category", body = CategoryDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such category", body = ErrorEnvelope),
        (status = 409, description = "Published stories still use it", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn update_category(
    State(state): App,
    IdParam(category_id): IdParam,
    _admin: Admin,
    Body(body): Body<CategoryUpdateRequest>,
) -> Result<Json<CategoryDto>, ApiError> {
    Ok(Json(
        taxonomy_service::update_category(&state.db, category_id, &body).await?,
    ))
}

/// `POST /api/v1/tags` (admin only).
#[utoipa::path(
    post,
    path = "/api/v1/tags",
    tag = "content",
    security(("bearer" = [])),
    request_body = TagCreateRequest,
    responses(
        (status = 201, description = "The new tag", body = TagDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn create_tag(
    State(state): App,
    _admin: Admin,
    Body(body): Body<TagCreateRequest>,
) -> Result<(http::StatusCode, Json<TagDto>), ApiError> {
    let tag = taxonomy_service::create_tag(&state.db, &body).await?;
    Ok((http::StatusCode::CREATED, Json(tag)))
}

/// `PATCH /api/v1/tags/{tag_id}` (admin only).
#[utoipa::path(
    patch,
    path = "/api/v1/tags/{tag_id}",
    tag = "content",
    security(("bearer" = [])),
    request_body = TagUpdateRequest,
    params(
        ("tag_id" = i64, Path, description = "Tag id"),
    ),
    responses(
        (status = 200, description = "The updated tag", body = TagDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such tag", body = ErrorEnvelope),
        (status = 409, description = "Published stories still use it", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn update_tag(
    State(state): App,
    IdParam(tag_id): IdParam,
    _admin: Admin,
    Body(body): Body<TagUpdateRequest>,
) -> Result<Json<TagDto>, ApiError> {
    Ok(Json(
        taxonomy_service::update_tag(&state.db, tag_id, &body).await?,
    ))
}

/// `GET /api/v1/admin/categories` (admin only).
#[utoipa::path(
    get,
    path = "/api/v1/admin/categories",
    operation_id = "admin_list_categories",
    tag = "admin",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size"),
        ("sort" = Option<String>, Query, description = "Whitelisted column"),
        ("order" = Option<String>, Query, description = "asc (default) or desc"),
    ),
    responses(
        (status = 200, description = "Every category, inactive included", body = Vec<CategoryAdminDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "An ordering value was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_categories(
    State(state): App,
    _admin: Admin,
    Query(query): Query<TaxonomyListQuery>,
    Settings(settings): Settings,
) -> Result<Response, ApiError> {
    let page = Pagination::from_query(&query.page, &settings, Some(100))?;
    let desc = direction(query.order.as_deref())? == "desc";
    let sort = query.sort.as_deref().unwrap_or("name");
    let (items, total) = taxonomy_service::admin_categories(
        &state.db,
        page,
        sort,
        if desc { "desc" } else { "asc" },
    )
    .await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `GET /api/v1/admin/tags` (admin only).
#[utoipa::path(
    get,
    path = "/api/v1/admin/tags",
    operation_id = "admin_list_tags",
    tag = "admin",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size"),
        ("sort" = Option<String>, Query, description = "Whitelisted column"),
        ("order" = Option<String>, Query, description = "asc (default) or desc"),
    ),
    responses(
        (status = 200, description = "Every tag, inactive included", body = Vec<TagAdminDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "An ordering value was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_tags(
    State(state): App,
    _admin: Admin,
    Query(query): Query<TaxonomyListQuery>,
    Settings(settings): Settings,
) -> Result<Response, ApiError> {
    let page = Pagination::from_query(&query.page, &settings, Some(100))?;
    let desc = direction(query.order.as_deref())? == "desc";
    let sort = query.sort.as_deref().unwrap_or("name");
    let (items, total) =
        taxonomy_service::admin_tags(&state.db, page, sort, if desc { "desc" } else { "asc" })
            .await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `POST /api/v1/admin/categories/{category_id}/detach` (admin only).
#[utoipa::path(
    post,
    path = "/api/v1/admin/categories/{category_id}/detach",
    tag = "admin",
    security(("bearer" = [])),
    params(
        ("category_id" = i64, Path, description = "Category id"),
    ),
    responses(
        (status = 200, description = "What the detach changed", body = TaxonomyDetachDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such category", body = ErrorEnvelope),
        (status = 422, description = "The id is not an integer", body = ErrorEnvelope),
    )
)]
pub async fn detach_category(
    State(state): App,
    IdParam(category_id): IdParam,
    Admin(actor_id): Admin,
) -> Result<Json<TaxonomyDetachDto>, ApiError> {
    let result = taxonomy_service::detach_category(&state.db, category_id, actor_id).await?;
    // A detach edits every live story carrying the record, so the whole cache is stale.
    crate::routes::invalidate_all_stories(&state).await;
    Ok(Json(result))
}

/// `POST /api/v1/admin/tags/{tag_id}/detach` (admin only).
#[utoipa::path(
    post,
    path = "/api/v1/admin/tags/{tag_id}/detach",
    tag = "admin",
    security(("bearer" = [])),
    params(
        ("tag_id" = i64, Path, description = "Tag id"),
    ),
    responses(
        (status = 200, description = "What the detach changed", body = TaxonomyDetachDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such tag", body = ErrorEnvelope),
        (status = 422, description = "The id is not an integer", body = ErrorEnvelope),
    )
)]
pub async fn detach_tag(
    State(state): App,
    IdParam(tag_id): IdParam,
    Admin(actor_id): Admin,
) -> Result<Json<TaxonomyDetachDto>, ApiError> {
    let result = taxonomy_service::detach_tag(&state.db, tag_id, actor_id).await?;
    // A detach edits every live story carrying the record, so the whole cache is stale.
    crate::routes::invalidate_all_stories(&state).await;
    Ok(Json(result))
}
