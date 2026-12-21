//! `/api/v1/admin/automation/*`, `/admin/outbox*` and `/admin/service-accounts` — the operator
//! console for the automation layer.
//!
//! Admin only. No endpoint here returns a secret, a key hash or the webhook secret: the plaintext
//! of a service key exists only at creation time, in the CLI.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::Response;
use kuytu_core::error::ApiError;
use serde::Deserialize;

use crate::dto::automation::{AutomationStatusDto, OutboxEventDto, ServiceAccountDto};
use crate::dto::common::ErrorEnvelope;
use crate::extract::admin::Admin;
use crate::extract::settings::Settings;
use crate::repo::automation::OutboxFilters;
use crate::routes::{App, Body, IdParam};
use crate::service::automation as automation_service;
use crate::service::pagination::{Pagination, RawPagination};

/// `PATCH /api/v1/admin/automation/mode`.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct ModeUpdate {
    pub mode: String,
}

/// `GET /api/v1/admin/automation/status` — mode, channel state, outbox health and the agreement
/// rate.
#[utoipa::path(
    get,
    path = "/api/v1/admin/automation/status",
    tag = "admin-automation",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The console payload", body = AutomationStatusDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
    )
)]
pub async fn status(
    State(state): App,
    Admin(_actor): Admin,
) -> Result<Json<AutomationStatusDto>, ApiError> {
    Ok(Json(
        automation_service::status(&state.db, &state.config).await?,
    ))
}

/// `PATCH /api/v1/admin/automation/mode` — switch the automation mode (audited).
#[utoipa::path(
    patch,
    path = "/api/v1/admin/automation/mode",
    tag = "admin-automation",
    security(("bearer" = [])),
    request_body = ModeUpdate,
    responses(
        (status = 200, description = "The console payload", body = AutomationStatusDto),
        (status = 422, description = "Unknown mode", body = ErrorEnvelope),
    )
)]
pub async fn update_mode(
    State(state): App,
    Admin(actor_id): Admin,
    Body(body): Body<ModeUpdate>,
) -> Result<Json<AutomationStatusDto>, ApiError> {
    Ok(Json(
        automation_service::set_mode(&state.db, &state.config, &body.mode, actor_id).await?,
    ))
}

/// The outbox query string.
#[derive(Debug, Default, Deserialize)]
pub struct OutboxQuery {
    pub status: Option<String>,
    pub event_type: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    #[serde(flatten)]
    pub page: RawPagination,
}

/// An ISO timestamp query value; an unparseable one is a 422 naming the field.
fn timestamp(raw: Option<&str>, field: &str) -> Result<Option<chrono::NaiveDateTime>, ApiError> {
    let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let trimmed = raw.trim_end_matches('Z');
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
    ] {
        if let Ok(value) = chrono::NaiveDateTime::parse_from_str(trimmed, format) {
            return Ok(Some(value));
        }
    }
    Err(ApiError::validation("Input should be a valid datetime").with_field(field))
}

/// `GET /api/v1/admin/outbox` — recent outbox rows, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/admin/outbox",
    tag = "admin-automation",
    security(("bearer" = [])),
    params(
        ("status" = Option<String>, Query, description = "Status"),
        ("event_type" = Option<String>, Query, description = "Event type"),
        ("since" = Option<String>, Query, description = "Since"),
        ("until" = Option<String>, Query, description = "Until"),
        ("skip" = Option<i64>, Query, description = "Skip"),
        ("limit" = Option<i64>, Query, description = "Limit"),
    ),
    responses(
        (status = 200, description = "The rows", body = Vec<OutboxEventDto>),
        (status = 422, description = "An invalid filter", body = ErrorEnvelope),
    )
)]
pub async fn list_outbox(
    State(state): App,
    Query(query): Query<OutboxQuery>,
    Admin(_actor): Admin,
    Settings(settings): Settings,
) -> Result<Response, ApiError> {
    let page = Pagination::from_query(&query.page, &settings, Some(50))?;
    if let Some(status) = query.status.as_deref()
        && !crate::repo::outbox::STATUSES.contains(&status)
    {
        // The refusal names the set it accepts, built from the one constant the console's filter
        // offers — a hand-written pair drifted once already (ADR-115) and would have dropped
        // `processing` here the day the claim was introduced (ADR-121).
        return Err(ApiError::validation(format!(
            "String should match pattern '^({})$'",
            crate::repo::outbox::STATUSES.join("|")
        ))
        .with_field("status"));
    }
    let filters = OutboxFilters {
        status: query.status.clone(),
        event_type: query.event_type.clone(),
        since: timestamp(query.since.as_deref(), "since")?,
        until: timestamp(query.until.as_deref(), "until")?,
    };
    let (rows, total) =
        automation_service::list_outbox(&state.db, &filters, page.skip, page.limit).await?;
    // The body stays a plain list; the total before `skip`/`limit` travels in the header, exactly
    // like the catalogue and the taxonomy lists (a filtered page of failures must be able to say
    // "1–50 of 214").
    Ok(crate::routes::with_total_count(rows, total))
}

/// `POST /api/v1/admin/outbox/{event_id}/requeue` — put a failed/dead event back in the queue.
#[utoipa::path(
    post,
    path = "/api/v1/admin/outbox/{event_id}/requeue",
    tag = "admin-automation",
    security(("bearer" = [])),
    params(
        ("event_id" = String, Path, description = "Event id"),
    ),
    responses(
        (status = 200, description = "The requeued row", body = OutboxEventDto),
        (status = 404, description = "No such event, or it was never failed", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn requeue(
    State(state): App,
    Path(event_id): Path<String>,
    Admin(actor_id): Admin,
) -> Result<Json<OutboxEventDto>, ApiError> {
    Ok(Json(
        automation_service::requeue(&state.db, &event_id, actor_id).await?,
    ))
}

/// `GET /api/v1/admin/service-accounts` — accounts with key prefixes, scopes and usage.
#[utoipa::path(
    get,
    path = "/api/v1/admin/service-accounts",
    tag = "admin-automation",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The accounts", body = Vec<ServiceAccountDto>),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
    )
)]
pub async fn list_service_accounts(
    State(state): App,
    Admin(_actor): Admin,
) -> Result<Json<Vec<ServiceAccountDto>>, ApiError> {
    Ok(Json(automation_service::service_accounts(&state.db).await?))
}

/// `POST /api/v1/admin/service-accounts/{account_id}/keys/{key_id}/revoke`.
#[utoipa::path(
    post,
    path = "/api/v1/admin/service-accounts/{account_id}/keys/{key_id}/revoke",
    tag = "admin-automation",
    security(("bearer" = [])),
    params(
        ("account_id" = i64, Path, description = "Account id"),
        ("key_id" = i64, Path, description = "Key id"),
    ),
    responses(
        (status = 200, description = "The account with its keys", body = ServiceAccountDto),
        (status = 404, description = "No such key", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn revoke_service_key(
    State(state): App,
    Path((account_id, key_id)): Path<(i64, i64)>,
    Admin(actor_id): Admin,
) -> Result<Json<ServiceAccountDto>, ApiError> {
    let _ = IdParam(account_id);
    Ok(Json(
        automation_service::revoke_service_key(&state.db, account_id, key_id, actor_id).await?,
    ))
}
