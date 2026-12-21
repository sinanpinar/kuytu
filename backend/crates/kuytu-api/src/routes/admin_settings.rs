//! `/api/v1/admin/settings` — the platform settings registry.
//!
//! Admin → Settings edits policy, limits and the e-mail *policy*; the relay itself is an
//! integration (ADR-056), so `test_app_settings.py` asserts that no SMTP key can appear here.

use axum::Json;
use axum::extract::State;
use kuytu_core::error::ApiError;

use crate::dto::settings::{SettingsResponse, SettingsUpdate};
use crate::extract::admin::Admin;
use crate::extract::settings::Settings;
use crate::routes::{App, Body};
use crate::service::app_settings as app_settings_service;

/// `GET /api/v1/admin/settings` — every tunable setting with its metadata.
#[utoipa::path(
    get,
    path = "/api/v1/admin/settings",
    tag = "admin-settings",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The registry with current values", body = SettingsResponse),
        (status = 401, description = "Missing or invalid access token", body = crate::dto::common::ErrorEnvelope),
        (status = 403, description = "Not an administrator", body = crate::dto::common::ErrorEnvelope),
    )
)]
pub async fn get_settings(
    Settings(settings): Settings,
    _admin: Admin,
) -> Result<Json<SettingsResponse>, ApiError> {
    Ok(Json(app_settings_service::response(&settings).await?))
}

/// `PUT /api/v1/admin/settings` — validate and persist a partial update.
#[utoipa::path(
    put,
    path = "/api/v1/admin/settings",
    tag = "admin-settings",
    security(("bearer" = [])),
    request_body = SettingsUpdate,
    responses(
        (status = 200, description = "The merged state after the change", body = SettingsResponse),
        (status = 401, description = "Missing or invalid access token", body = crate::dto::common::ErrorEnvelope),
        (status = 403, description = "Not an administrator", body = crate::dto::common::ErrorEnvelope),
        (status = 422, description = "An unknown key or a value outside its bounds", body = crate::dto::common::ErrorEnvelope),
    )
)]
pub async fn update_settings(
    State(state): App,
    Admin(actor_id): Admin,
    Body(body): Body<SettingsUpdate>,
) -> Result<Json<SettingsResponse>, ApiError> {
    Ok(Json(
        app_settings_service::save(&state.db, &body.values, actor_id).await?,
    ))
}
