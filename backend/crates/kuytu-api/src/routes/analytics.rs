//! `/api/v1/analytics/config` — the public tracker configuration.
//!
//! The web app renders the Umami tag from this, and `src/proxy.ts` builds the content security
//! policy from the same answer. Serving it from the API instead of baking it into the frontend is
//! what lets an operator change the website id without a rebuild (ADR-083).

use axum::Json;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use http::header::CACHE_CONTROL;
use kuytu_core::error::ApiError;

use crate::dto::analytics::AnalyticsConfigDto;
use crate::routes::App;
use crate::service::analytics;
use crate::service::integration_settings as integrations;

/// `GET /api/v1/analytics/config` — what to render, or the disabled marker.
#[utoipa::path(
    get,
    path = "/api/v1/analytics/config",
    tag = "analytics",
    responses(
        (status = 200, description = "Tracker configuration; every field is null when disabled", body = AnalyticsConfigDto),
    )
)]
pub async fn analytics_config(State(state): App) -> Result<Response, ApiError> {
    let values = integrations::values(&state.db, &state.config, "umami").await?;
    let config = analytics::config(&values);
    // A short cache keeps every document from asking the API while still letting a saved change
    // take effect within a minute — the window `src/proxy.ts` also caches for.
    Ok(([(CACHE_CONTROL, "public, max-age=60")], Json(config)).into_response())
}
