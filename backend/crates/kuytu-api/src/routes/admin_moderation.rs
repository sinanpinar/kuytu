//! Admin/moderator account and policy surface: roles, the audit log and banned terms.
//!
//! The audit log is the reason these live together: every action here writes exactly one entry, and
//! the endpoint that shows the entries is right next to the writers.

use axum::Json;
use axum::extract::{Query, State};
use kuytu_core::error::ApiError;

use crate::dto::auth::MessageResponse;
use crate::dto::common::ErrorEnvelope;
use crate::dto::moderation::SanctionDto;
use crate::dto::moderation::{
    AuditLogDto, BannedTermCreateRequest, BannedTermDto, RoleUpdateRequest,
};
use crate::dto::user::{UserAdminDto, UserPublicDto};
use crate::extract::admin::Admin;
use crate::extract::moderator::Moderator;
use crate::extract::settings::Settings;
use crate::routes::{App, Body, IdParam};
use crate::service::admin_user;
use crate::service::banned_term as banned_term_service;
use crate::service::pagination::{Pagination, RawPagination};

/// The audit-log query.
#[derive(Debug, Default, serde::Deserialize)]
pub struct AuditLogQuery {
    #[serde(flatten)]
    pub page: RawPagination,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub target_type: Option<String>,
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub order: Option<String>,
}

/// `PATCH /api/v1/admin/users/{user_id}/role` (admin only).
#[utoipa::path(
    patch,
    path = "/api/v1/admin/users/{user_id}/role",
    tag = "admin",
    security(("bearer" = [])),
    request_body = RoleUpdateRequest,
    params(
        ("user_id" = i64, Path, description = "User id"),
    ),
    responses(
        (status = 200, description = "The account with its new role", body = UserPublicDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such user", body = ErrorEnvelope),
        (status = 422, description = "The role is not one of the four", body = ErrorEnvelope),
    )
)]
pub async fn change_role(
    State(state): App,
    IdParam(user_id): IdParam,
    Admin(actor_id): Admin,
    Body(body): Body<RoleUpdateRequest>,
) -> Result<Json<UserPublicDto>, ApiError> {
    Ok(Json(
        admin_user::change_role(&state.db, actor_id, user_id, &body.role).await?,
    ))
}

/// `GET /api/v1/admin/audit-log` (admin only).
#[utoipa::path(
    get,
    path = "/api/v1/admin/audit-log",
    tag = "admin",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
        ("action" = Option<String>, Query, description = "Filter by action"),
        ("target_type" = Option<String>, Query, description = "Filter by target type"),
        ("sort" = Option<String>, Query, description = "created_at (default), id, action, actor_id"),
        ("order" = Option<String>, Query, description = "asc or desc (default)"),
    ),
    responses(
        (status = 200, description = "Newest entries first", body = Vec<AuditLogDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "An ordering value was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_audit_log(
    State(state): App,
    _admin: Admin,
    Query(query): Query<AuditLogQuery>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let page = Pagination::from_query(&query.page, &settings, Some(50))?;
    let descending = match query.order.as_deref() {
        None | Some("desc") => true,
        Some("asc") => false,
        Some(_) => {
            return Err(ApiError::validation("Input should be 'asc' or 'desc'").with_field("order"));
        }
    };
    let sort = query.sort.as_deref().unwrap_or("created_at");
    let clause = crate::repo::audit::order_clause(sort, descending).ok_or_else(|| {
        ApiError::validation(format!("Unknown sort column: {sort}")).with_field("sort")
    })?;
    let (items, total) = crate::service::audit::list(
        &state.db,
        query.action.as_deref(),
        query.target_type.as_deref(),
        page.skip,
        page.limit,
        clause,
    )
    .await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `GET /api/v1/admin/banned-terms` (moderator+).
#[utoipa::path(
    get,
    path = "/api/v1/admin/banned-terms",
    tag = "admin",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size"),
    ),
    responses(
        (status = 200, description = "The terms, newest first", body = Vec<BannedTermDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 422, description = "A bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_banned_terms(
    State(state): App,
    _actor: Moderator,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let page = Pagination::from_query(&raw, &settings, Some(100))?;
    let (items, total) = banned_term_service::list(&state.db, page.skip, page.limit).await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `POST /api/v1/admin/banned-terms` (moderator+).
#[utoipa::path(
    post,
    path = "/api/v1/admin/banned-terms",
    tag = "admin",
    security(("bearer" = [])),
    request_body = BannedTermCreateRequest,
    responses(
        (status = 201, description = "The new term", body = BannedTermDto),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 422, description = "The term failed validation", body = ErrorEnvelope),
    )
)]
pub async fn add_banned_term(
    State(state): App,
    Moderator(actor_id): Moderator,
    Body(body): Body<BannedTermCreateRequest>,
) -> Result<(http::StatusCode, Json<BannedTermDto>), ApiError> {
    let term = banned_term_service::add(&state.db, actor_id, &body).await?;
    Ok((http::StatusCode::CREATED, Json(term)))
}

/// `DELETE /api/v1/admin/banned-terms/{term_id}` (moderator+).
#[utoipa::path(
    delete,
    path = "/api/v1/admin/banned-terms/{term_id}",
    tag = "admin",
    security(("bearer" = [])),
    params(
        ("term_id" = i64, Path, description = "Term id"),
    ),
    responses(
        (status = 200, description = "Removed", body = MessageResponse),
        (status = 403, description = "Not staff", body = ErrorEnvelope),
        (status = 404, description = "No such term", body = ErrorEnvelope),
        (status = 422, description = "The id is not an integer", body = ErrorEnvelope),
    )
)]
pub async fn remove_banned_term(
    State(state): App,
    IdParam(term_id): IdParam,
    Moderator(actor_id): Moderator,
) -> Result<Json<MessageResponse>, ApiError> {
    banned_term_service::remove(&state.db, term_id, actor_id).await?;
    Ok(Json(MessageResponse::new("Banned term removed")))
}

// ── Admin user directory (ADR-035) ─────────────────────────────────────────

/// The directory query string.
#[derive(Debug, Default, serde::Deserialize)]
pub struct DirectoryQuery {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub order: Option<String>,
    #[serde(flatten)]
    pub page: RawPagination,
}

/// `GET /api/v1/admin/users` — the account directory with server-side ordering (admin only).
#[utoipa::path(
    get,
    path = "/api/v1/admin/users",
    tag = "admin-users",
    security(("bearer" = [])),
    params(
        ("q" = Option<String>, Query, description = "Q"),
        ("role" = Option<String>, Query, description = "Role"),
        ("status" = Option<String>, Query, description = "Status"),
        ("skip" = Option<i64>, Query, description = "Skip"),
        ("limit" = Option<i64>, Query, description = "Limit"),
        ("sort" = Option<String>, Query, description = "Sort"),
        ("order" = Option<String>, Query, description = "Order"),
    ),
    responses(
        (status = 200, description = "A page of accounts", body = Vec<UserAdminDto>),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "An unknown filter, sort or order", body = ErrorEnvelope),
    )
)]
pub async fn list_users(
    State(state): App,
    Query(query): Query<DirectoryQuery>,
    Admin(_actor): Admin,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let page = Pagination::from_query(&query.page, &settings, Some(50))?;
    if let Some(role) = query.role.as_deref()
        && !["user", "author", "moderator", "admin"].contains(&role)
    {
        return Err(ApiError::validation(
            "Input should be 'user', 'author', 'moderator' or 'admin'",
        )
        .with_field("role"));
    }
    if let Some(status) = query.status.as_deref()
        && !["active", "banned", "suspended", "shadow_banned"].contains(&status)
    {
        return Err(ApiError::validation(
            "Input should be 'active', 'banned', 'suspended' or 'shadow_banned'",
        )
        .with_field("status"));
    }
    let filters = crate::repo::user::DirectoryFilters {
        query: query.q.clone(),
        role: query.role.clone(),
        status: query.status.clone(),
    };
    let (items, total) = crate::service::moderation::list_users(
        &state.db,
        &filters,
        query.sort.as_deref(),
        query.order.as_deref(),
        page.skip,
        page.limit,
    )
    .await?;

    Ok(crate::routes::with_total_count(items, total))
}

/// `GET /api/v1/admin/users/{user_id}` — one account as the directory sees it.
#[utoipa::path(
    get,
    path = "/api/v1/admin/users/{user_id}",
    tag = "admin-users",
    security(("bearer" = [])),
    params(
        ("user_id" = i64, Path, description = "User id"),
    ),
    responses(
        (status = 200, description = "The account", body = UserAdminDto),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn get_user(
    State(state): App,
    IdParam(user_id): IdParam,
    Admin(_actor): Admin,
) -> Result<Json<UserAdminDto>, ApiError> {
    Ok(Json(
        crate::service::moderation::admin_user(&state.db, user_id).await?,
    ))
}

// ── Sanctions (moderator+) ─────────────────────────────────────────────────

/// `POST /api/v1/admin/users/{user_id}/ban`.
#[utoipa::path(
    post,
    path = "/api/v1/admin/users/{user_id}/ban",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = crate::dto::moderation::SanctionReasonRequest,
    params(
        ("user_id" = i64, Path, description = "User id"),
    ),
    responses(
        (status = 200, description = "The sanction", body = SanctionDto),
        (status = 403, description = "Yourself or a peer", body = ErrorEnvelope),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn ban_user(
    State(state): App,
    IdParam(user_id): IdParam,
    Moderator(actor_id): Moderator,
    Body(body): Body<crate::dto::moderation::SanctionReasonRequest>,
) -> Result<Json<SanctionDto>, ApiError> {
    let mut redis = state.redis.clone();
    Ok(Json(
        crate::service::moderation::ban_user(
            &state.db,
            &mut redis,
            actor_id,
            user_id,
            body.reason.as_deref().unwrap_or(""),
        )
        .await?,
    ))
}

/// `POST /api/v1/admin/users/{user_id}/unban`.
#[utoipa::path(
    post,
    path = "/api/v1/admin/users/{user_id}/unban",
    tag = "moderation",
    security(("bearer" = [])),
    params(
        ("user_id" = i64, Path, description = "User id"),
    ),
    responses(
        (status = 200, description = "The sanction", body = SanctionDto),
        (status = 403, description = "Yourself or a peer", body = ErrorEnvelope),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn unban_user(
    State(state): App,
    IdParam(user_id): IdParam,
    Moderator(actor_id): Moderator,
) -> Result<Json<SanctionDto>, ApiError> {
    Ok(Json(
        crate::service::moderation::unban_user(&state.db, actor_id, user_id).await?,
    ))
}

/// `POST /api/v1/admin/users/{user_id}/suspend`.
#[utoipa::path(
    post,
    path = "/api/v1/admin/users/{user_id}/suspend",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = crate::dto::moderation::SuspendRequest,
    params(
        ("user_id" = i64, Path, description = "User id"),
    ),
    responses(
        (status = 200, description = "The sanction", body = SanctionDto),
        (status = 403, description = "Yourself or a peer", body = ErrorEnvelope),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn suspend_user(
    State(state): App,
    IdParam(user_id): IdParam,
    Moderator(actor_id): Moderator,
    Body(body): Body<crate::dto::moderation::SuspendRequest>,
) -> Result<Json<SanctionDto>, ApiError> {
    let mut redis = state.redis.clone();
    Ok(Json(
        crate::service::moderation::suspend_user(&state.db, &mut redis, actor_id, user_id, &body)
            .await?,
    ))
}

/// `POST /api/v1/admin/users/{user_id}/shadow-ban`.
#[utoipa::path(
    post,
    path = "/api/v1/admin/users/{user_id}/shadow-ban",
    tag = "moderation",
    security(("bearer" = [])),
    request_body = crate::dto::moderation::SanctionReasonRequest,
    params(
        ("user_id" = i64, Path, description = "User id"),
    ),
    responses(
        (status = 200, description = "The sanction", body = SanctionDto),
        (status = 403, description = "Yourself or a peer", body = ErrorEnvelope),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn shadow_ban_user(
    State(state): App,
    IdParam(user_id): IdParam,
    Moderator(actor_id): Moderator,
    Body(body): Body<crate::dto::moderation::SanctionReasonRequest>,
) -> Result<Json<SanctionDto>, ApiError> {
    Ok(Json(
        crate::service::moderation::shadow_ban_user(&state.db, actor_id, user_id, &body).await?,
    ))
}
