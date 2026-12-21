//! `/health` and `/ready`.
//!
//! `/health` answers as soon as the process is listening. `/ready` proves the two dependencies
//! the API cannot serve without — MySQL and Redis — and answers `503` with a per-dependency
//! message when either is unreachable, which is what the Compose healthcheck and the frontend
//! gate read.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use kuytu_core::{AppState, db, redis};
use serde_json::{Value, json};

/// Liveness: the process is up and serving.
#[utoipa::path(
    get,
    path = "/health",
    tag = "infra",
    responses((status = 200, description = "The process is serving", body = serde_json::Value))
)]
pub async fn health() -> Json<Value> {
    Json(json!({"status": "healthy", "app": "kuytu"}))
}

/// Readiness: MySQL and Redis both answer.
#[utoipa::path(
    get,
    path = "/ready",
    tag = "infra",
    responses(
        (status = 200, description = "Both dependencies answer", body = serde_json::Value),
        (status = 503, description = "A dependency is unreachable", body = serde_json::Value),
    )
)]
pub async fn ready(State(state): State<AppState>) -> Response {
    let mut overall = "healthy";
    let mut database = "ok".to_owned();
    let mut redis_status = "ok".to_owned();

    if let Err(error) = db::ping(&state.db).await {
        database = format!("error: {error}");
        overall = "degraded";
    }

    let mut connection = state.redis.clone();
    if let Err(error) = redis::ping(&mut connection).await {
        redis_status = format!("error: {error}");
        overall = "degraded";
    }

    let status = if overall == "healthy" {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    (
        status,
        Json(json!({
            "status": overall,
            "database": database,
            "redis": redis_status,
        })),
    )
        .into_response()
}
