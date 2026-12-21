//! `/api/v1/ai-stories/*` — paid generation: the user endpoints, the n8n callbacks and the admin
//! price/settings console.
//!
//! The user endpoints need a signed-in account; every callback needs a service key holding
//! `stories:generate`; the console is admin only.

use axum::Json;
use axum::extract::{Path, Query, State};
use kuytu_core::error::ApiError;
use serde::Deserialize;

use crate::dto::ai_generation::{
    AiAdminJobDto, AiConfigDto, AiFailureRequest, AiJobCreate, AiJobDto, AiPriceDto,
    AiPricesUpdate, AiProgressRequest, AiRefundRequest, AiResultRequest, AiSettingsDto,
    AiSettingsUpdate, AiStartRequest,
};
use crate::dto::common::ErrorEnvelope;
use crate::extract::actor::Actor;
use crate::extract::admin::Admin;
use crate::extract::current_user::CurrentUser;
use crate::extract::settings::Settings;
use crate::extract::verified::VerifiedUser;
use crate::routes::{App, Body};
use crate::service::ai_generation as ai_service;
use crate::service::pagination::{Pagination, RawPagination};

/// `GET /api/v1/ai-stories/config` — prices, limits, test mode and the caller's balance.
#[utoipa::path(
    get,
    path = "/api/v1/ai-stories/config",
    tag = "ai-stories",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The generation config", body = AiConfigDto),
        (status = 401, description = "Missing token", body = ErrorEnvelope),
    )
)]
pub async fn config(
    State(state): App,
    CurrentUser(user_id): CurrentUser,
) -> Result<Json<AiConfigDto>, ApiError> {
    Ok(Json(ai_service::config(&state.db, user_id).await?))
}

/// `POST /api/v1/ai-stories/jobs` — charge the wallet, create the job, queue the event.
#[utoipa::path(
    post,
    path = "/api/v1/ai-stories/jobs",
    tag = "ai-stories",
    security(("bearer" = [])),
    request_body = AiJobCreate,
    responses(
        (status = 202, description = "The queued job", body = AiJobDto),
        (status = 402, description = "Not enough coins", body = ErrorEnvelope),
        (status = 409, description = "Disabled, limited or already active", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn create_job(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<AiJobCreate>,
) -> Result<(http::StatusCode, Json<AiJobDto>), ApiError> {
    Ok((
        http::StatusCode::ACCEPTED,
        Json(ai_service::create_job(&state.db, user_id, &body).await?),
    ))
}

/// `GET /api/v1/ai-stories/jobs` — the caller's own jobs.
#[utoipa::path(
    get,
    path = "/api/v1/ai-stories/jobs",
    tag = "ai-stories",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The jobs", body = Vec<AiJobDto>),
    )
)]
pub async fn list_jobs(
    State(state): App,
    CurrentUser(user_id): CurrentUser,
) -> Result<Json<Vec<AiJobDto>>, ApiError> {
    Ok(Json(ai_service::list_jobs(&state.db, user_id).await?))
}

/// `GET /api/v1/ai-stories/jobs/{job_id}`.
#[utoipa::path(
    get,
    path = "/api/v1/ai-stories/jobs/{job_id}",
    tag = "ai-stories",
    security(("bearer" = [])),
    params(
        ("job_id" = String, Path, description = "Job id"),
    ),
    responses(
        (status = 200, description = "The job", body = AiJobDto),
        (status = 404, description = "No such job for this account", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn get_job(
    State(state): App,
    Path(job_id): Path<String>,
    CurrentUser(user_id): CurrentUser,
) -> Result<Json<AiJobDto>, ApiError> {
    Ok(Json(ai_service::job(&state.db, user_id, &job_id).await?))
}

/// `POST /api/v1/ai-stories/jobs/{job_id}/cancel` — a queued job only, refunded in full.
#[utoipa::path(
    post,
    path = "/api/v1/ai-stories/jobs/{job_id}/cancel",
    tag = "ai-stories",
    security(("bearer" = [])),
    params(
        ("job_id" = String, Path, description = "Job id"),
    ),
    responses(
        (status = 200, description = "The cancelled job", body = AiJobDto),
        (status = 409, description = "The job already started", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn cancel_job(
    State(state): App,
    Path(job_id): Path<String>,
    CurrentUser(user_id): CurrentUser,
) -> Result<Json<AiJobDto>, ApiError> {
    Ok(Json(
        ai_service::cancel_job(&state.db, user_id, &job_id).await?,
    ))
}

// ── n8n callbacks (`stories:generate`) ─────────────────────────────────────

/// `POST /api/v1/ai-stories/jobs/{job_id}/start`.
#[utoipa::path(
    post,
    path = "/api/v1/ai-stories/jobs/{job_id}/start",
    tag = "ai-stories",
    security(("bearer" = [])),
    request_body = Option<AiStartRequest>,
    params(
        ("job_id" = String, Path, description = "Job id"),
    ),
    responses(
        (status = 200, description = "The running job", body = AiJobDto),
        (status = 403, description = "The key lacks `stories:generate`", body = ErrorEnvelope),
        (status = 409, description = "Not queued", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn start_job(
    State(state): App,
    Path(job_id): Path<String>,
    actor: Actor,
    body: Option<Json<AiStartRequest>>,
) -> Result<Json<AiJobDto>, ApiError> {
    actor.require_scope("stories:generate")?;
    let body = body.map(|Json(value)| value);
    Ok(Json(
        ai_service::start_job(&state.db, &job_id, body.as_ref()).await?,
    ))
}

/// `POST /api/v1/ai-stories/jobs/{job_id}/progress`.
#[utoipa::path(
    post,
    path = "/api/v1/ai-stories/jobs/{job_id}/progress",
    tag = "ai-stories",
    security(("bearer" = [])),
    request_body = AiProgressRequest,
    params(
        ("job_id" = String, Path, description = "Job id"),
    ),
    responses(
        (status = 200, description = "The job", body = AiJobDto),
        (status = 409, description = "Not running", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn progress(
    State(state): App,
    Path(job_id): Path<String>,
    actor: Actor,
    Body(body): Body<AiProgressRequest>,
) -> Result<Json<AiJobDto>, ApiError> {
    actor.require_scope("stories:generate")?;
    Ok(Json(ai_service::progress(&state.db, &job_id, &body).await?))
}

/// `POST /api/v1/ai-stories/jobs/{job_id}/result` — create the story or append the missing
/// chapters.
#[utoipa::path(
    post,
    path = "/api/v1/ai-stories/jobs/{job_id}/result",
    tag = "ai-stories",
    security(("bearer" = [])),
    request_body = AiResultRequest,
    params(
        ("job_id" = String, Path, description = "Job id"),
    ),
    responses(
        (status = 200, description = "The job", body = AiJobDto),
        (status = 409, description = "A stale attempt or a finished job", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn result(
    State(state): App,
    Path(job_id): Path<String>,
    actor: Actor,
    Body(body): Body<AiResultRequest>,
) -> Result<Json<AiJobDto>, ApiError> {
    actor.require_scope("stories:generate")?;
    Ok(Json(
        ai_service::process_result(&state.db, &job_id, &body).await?,
    ))
}

/// `POST /api/v1/ai-stories/jobs/{job_id}/failure` — refund the undelivered chapters.
#[utoipa::path(
    post,
    path = "/api/v1/ai-stories/jobs/{job_id}/failure",
    tag = "ai-stories",
    security(("bearer" = [])),
    request_body = AiFailureRequest,
    params(
        ("job_id" = String, Path, description = "Job id"),
    ),
    responses(
        (status = 200, description = "The failed job", body = AiJobDto),
        (status = 409, description = "Already finished", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn failure(
    State(state): App,
    Path(job_id): Path<String>,
    actor: Actor,
    Body(body): Body<AiFailureRequest>,
) -> Result<Json<AiJobDto>, ApiError> {
    actor.require_scope("stories:generate")?;
    Ok(Json(ai_service::fail_job(&state.db, &job_id, &body).await?))
}

// ── Admin ──────────────────────────────────────────────────────────────────

/// `GET /api/v1/admin/ai-stories/prices`.
#[utoipa::path(
    get,
    path = "/api/v1/admin/ai-stories/prices",
    tag = "ai-stories",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The price matrix", body = Vec<AiPriceDto>),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
    )
)]
pub async fn admin_prices(
    State(state): App,
    Admin(_actor): Admin,
) -> Result<Json<Vec<AiPriceDto>>, ApiError> {
    Ok(Json(ai_service::admin_prices(&state.db).await?))
}

/// `PATCH /api/v1/admin/ai-stories/prices`.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/ai-stories/prices",
    tag = "ai-stories",
    security(("bearer" = [])),
    request_body = AiPricesUpdate,
    responses(
        (status = 200, description = "The price matrix", body = Vec<AiPriceDto>),
        (status = 422, description = "Invalid tier", body = ErrorEnvelope),
    )
)]
pub async fn update_prices(
    State(state): App,
    Admin(actor_id): Admin,
    Body(body): Body<AiPricesUpdate>,
) -> Result<Json<Vec<AiPriceDto>>, ApiError> {
    Ok(Json(
        ai_service::update_prices(&state.db, actor_id, &body.prices).await?,
    ))
}

/// `GET /api/v1/admin/ai-stories/settings`.
#[utoipa::path(
    get,
    path = "/api/v1/admin/ai-stories/settings",
    tag = "ai-stories",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The settings", body = AiSettingsDto),
    )
)]
pub async fn admin_settings(
    State(state): App,
    Admin(_actor): Admin,
) -> Result<Json<AiSettingsDto>, ApiError> {
    Ok(Json(ai_service::admin_settings(&state.db).await?))
}

/// `PATCH /api/v1/admin/ai-stories/settings`.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/ai-stories/settings",
    operation_id = "update_ai_settings",
    tag = "ai-stories",
    security(("bearer" = [])),
    request_body = AiSettingsUpdate,
    responses(
        (status = 200, description = "The settings", body = AiSettingsDto),
        (status = 422, description = "An out-of-range or unordered limit", body = ErrorEnvelope),
    )
)]
pub async fn update_settings(
    State(state): App,
    Admin(actor_id): Admin,
    Body(body): Body<AiSettingsUpdate>,
) -> Result<Json<AiSettingsDto>, ApiError> {
    Ok(Json(
        ai_service::update_settings(&state.db, actor_id, &body).await?,
    ))
}

/// The admin job list query.
#[derive(Debug, Default, Deserialize)]
pub struct AdminJobsQuery {
    pub status: Option<String>,
    #[serde(flatten)]
    pub page: RawPagination,
}

/// `GET /api/v1/admin/ai-stories/jobs`.
#[utoipa::path(
    get,
    path = "/api/v1/admin/ai-stories/jobs",
    tag = "ai-stories",
    security(("bearer" = [])),
    params(
        ("status" = Option<String>, Query, description = "Status"),
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
    ),
    responses(
        (status = 200, description = "Every job", body = Vec<AiAdminJobDto>),
        (status = 422, description = "An over-long status filter", body = ErrorEnvelope),
    )
)]
pub async fn admin_jobs(
    State(state): App,
    Query(query): Query<AdminJobsQuery>,
    Admin(_actor): Admin,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    if query
        .status
        .as_deref()
        .is_some_and(|value| value.len() > 32)
    {
        return Err(
            ApiError::validation("String should have at most 32 characters").with_field("status"),
        );
    }
    // Paged since ADR-120: this list answered the whole table, against the shared pagination rule.
    let page = Pagination::from_query(&query.page, &settings, Some(50))?;
    let (items, total) =
        ai_service::admin_jobs(&state.db, query.status.as_deref(), page.skip, page.limit).await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `POST /api/v1/admin/ai-stories/jobs/{job_id}/refund`.
#[utoipa::path(
    post,
    path = "/api/v1/admin/ai-stories/jobs/{job_id}/refund",
    tag = "ai-stories",
    security(("bearer" = [])),
    request_body = AiRefundRequest,
    params(
        ("job_id" = String, Path, description = "Job id"),
    ),
    responses(
        (status = 200, description = "The job", body = AiJobDto),
        (status = 409, description = "Nothing left to refund", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn admin_refund(
    State(state): App,
    Path(job_id): Path<String>,
    Admin(actor_id): Admin,
    Body(body): Body<AiRefundRequest>,
) -> Result<Json<AiJobDto>, ApiError> {
    Ok(Json(
        ai_service::admin_refund(&state.db, actor_id, &job_id, &body).await?,
    ))
}
