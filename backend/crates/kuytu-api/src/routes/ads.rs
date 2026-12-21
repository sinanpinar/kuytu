//! `/api/v1/ads` — delivery, and the admin console for placements, campaigns and counter flushes.
//!
//! `GET /ads` answers `204 No Content` for an active subscriber, so the client simply renders
//! nothing.

use axum::Json;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use kuytu_core::error::ApiError;

use crate::dto::ads::{
    AdCampaignCreate, AdCampaignDto, AdCampaignUpdate, AdClickDto, AdCountersFlushDto, AdDto,
    AdPlacementCreate, AdPlacementDto, AdPlacementUpdate, AdSlotDto,
};
use crate::dto::common::ErrorEnvelope;
use crate::extract::admin::Admin;
use crate::extract::optional_user::OptionalUser;
use crate::extract::settings::Settings;
use crate::routes::{App, Body, IdParam};
use crate::service::ads as ads_service;
use crate::service::pagination::{Pagination, RawPagination};

/// The delivery query.
#[derive(Debug, Default, serde::Deserialize)]
pub struct AdsQuery {
    pub placement: Option<String>,
    pub limit: Option<String>,
}

/// `GET /api/v1/ads` — up to `limit` creatives for one slot, or `204` for a subscriber.
#[utoipa::path(
    get,
    path = "/api/v1/ads",
    tag = "ads",
    params(
        ("placement" = Option<String>, Query, description = "Placement"),
        ("limit" = Option<i64>, Query, description = "Limit"),
    ),
    responses(
        (status = 200, description = "The creatives", body = Vec<AdDto>),
        (status = 204, description = "No ads: the viewer is a subscriber"),
        (status = 404, description = "Unknown placement", body = ErrorEnvelope),
        (status = 422, description = "Invalid limit", body = ErrorEnvelope),
    )
)]
pub async fn get_ads(
    State(state): App,
    Settings(settings): Settings,
    Query(query): Query<AdsQuery>,
    OptionalUser(user_id): OptionalUser,
) -> Result<Response, ApiError> {
    let limit = match query.limit.as_deref() {
        None => 1,
        Some(raw) => raw.trim().parse::<i64>().map_err(|_| {
            ApiError::validation(
                "Input should be a valid integer, unable to parse string as an integer",
            )
            .with_field("limit")
        })?,
    };
    let mut redis = state.redis.clone();
    let Some(ads) = ads_service::get_ads(
        &state.db,
        &settings,
        &mut redis,
        user_id,
        query.placement.as_deref(),
        limit,
    )
    .await?
    else {
        // "Do not advertise to this viewer": a subscriber, `ADS_ENABLED` off, or a slot an
        // operator switched off. The status code is the signal, so the client renders nothing at
        // all — including the third-party network (ADR-125/129).
        return Ok(http::StatusCode::NO_CONTENT.into_response());
    };
    Ok(Json(ads).into_response())
}

/// `GET /api/v1/ads/slots` — the network slots a page may render, with their frame URLs built.
///
/// Public and cacheable: this is configuration, not a decision about a person. Whether a given
/// reader may be advertised to is `GET /ads`, which answers `204`.
#[utoipa::path(
    get,
    path = "/api/v1/ads/slots",
    tag = "ads",
    responses(
        (status = 200, description = "The configured network slots", body = Vec<AdSlotDto>),
    )
)]
pub async fn get_slots(State(state): App) -> Result<Response, ApiError> {
    let slots = ads_service::slots(&state.db).await?;
    Ok(Json(slots).into_response())
}

/// `POST /api/v1/ads/{campaign_id}/click` — buffered in Redis, answered 202.
#[utoipa::path(
    post,
    path = "/api/v1/ads/{campaign_id}/click",
    tag = "ads",
    params(
        ("campaign_id" = i64, Path, description = "Campaign id"),
    ),
    responses(
        (status = 202, description = "The click was counted", body = AdClickDto),
        (status = 404, description = "No such active campaign", body = ErrorEnvelope),
        (status = 409, description = "The campaign reached its click limit", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn record_click(
    State(state): App,
    IdParam(campaign_id): IdParam,
) -> Result<(http::StatusCode, Json<AdClickDto>), ApiError> {
    let mut redis = state.redis.clone();
    Ok((
        http::StatusCode::ACCEPTED,
        Json(ads_service::record_click(&state.db, &mut redis, campaign_id).await?),
    ))
}

/// `GET /api/v1/admin/ad-placements`.
#[utoipa::path(
    get,
    path = "/api/v1/admin/ad-placements",
    tag = "ads",
    security(("bearer" = [])),
    params(
        ("active_only" = Option<bool>, Query, description = "Active only"),
    ),
    responses(
        (status = 200, description = "The slots", body = Vec<AdPlacementDto>),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn list_placements(
    State(state): App,
    Query(query): Query<PlacementQuery>,
    Admin(_actor): Admin,
) -> Result<Json<Vec<AdPlacementDto>>, ApiError> {
    Ok(Json(
        ads_service::placements(&state.db, query.active_only.unwrap_or(false)).await?,
    ))
}

/// The placement list query.
#[derive(Debug, Default, serde::Deserialize)]
pub struct PlacementQuery {
    pub active_only: Option<bool>,
}

/// `POST /api/v1/admin/ad-placements`.
#[utoipa::path(
    post,
    path = "/api/v1/admin/ad-placements",
    tag = "ads",
    security(("bearer" = [])),
    request_body = AdPlacementCreate,
    responses(
        (status = 201, description = "The slot", body = AdPlacementDto),
        (status = 409, description = "The name is taken", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn create_placement(
    State(state): App,
    Admin(actor_id): Admin,
    Body(body): Body<AdPlacementCreate>,
) -> Result<(http::StatusCode, Json<AdPlacementDto>), ApiError> {
    Ok((
        http::StatusCode::CREATED,
        Json(ads_service::create_placement(&state.db, actor_id, &body).await?),
    ))
}

/// `PATCH /api/v1/admin/ad-placements/{placement_id}`.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/ad-placements/{placement_id}",
    tag = "ads",
    security(("bearer" = [])),
    request_body = AdPlacementUpdate,
    params(
        ("placement_id" = i64, Path, description = "Placement id"),
    ),
    responses(
        (status = 200, description = "The slot", body = AdPlacementDto),
        (status = 404, description = "No such slot", body = ErrorEnvelope),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn update_placement(
    State(state): App,
    IdParam(placement_id): IdParam,
    Admin(actor_id): Admin,
    Body(body): Body<AdPlacementUpdate>,
) -> Result<Json<AdPlacementDto>, ApiError> {
    Ok(Json(
        ads_service::update_placement(&state.db, actor_id, placement_id, &body).await?,
    ))
}

/// The campaign list query.
#[derive(Debug, Default, serde::Deserialize)]
pub struct CampaignQuery {
    pub placement_id: Option<i64>,
    #[serde(flatten)]
    pub page: RawPagination,
}

/// `GET /api/v1/admin/ad-campaigns`.
#[utoipa::path(
    get,
    path = "/api/v1/admin/ad-campaigns",
    tag = "ads",
    security(("bearer" = [])),
    params(
        ("placement_id" = Option<i64>, Query, description = "Placement id"),
        ("skip" = Option<i64>, Query, description = "Skip"),
        ("limit" = Option<i64>, Query, description = "Limit"),
    ),
    responses(
        (status = 200, description = "The campaigns", body = Vec<AdCampaignDto>),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "Invalid pagination", body = ErrorEnvelope),
    )
)]
pub async fn list_campaigns(
    State(state): App,
    Query(query): Query<CampaignQuery>,
    Admin(_actor): Admin,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let page = Pagination::from_query(&query.page, &settings, Some(50))?;
    let (items, total) =
        ads_service::campaigns(&state.db, query.placement_id, page.skip, page.limit).await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `POST /api/v1/admin/ad-campaigns`.
#[utoipa::path(
    post,
    path = "/api/v1/admin/ad-campaigns",
    tag = "ads",
    security(("bearer" = [])),
    request_body = AdCampaignCreate,
    responses(
        (status = 201, description = "The campaign", body = AdCampaignDto),
        (status = 404, description = "No such placement", body = ErrorEnvelope),
        (status = 422, description = "Invalid creative or window", body = ErrorEnvelope),
    )
)]
pub async fn create_campaign(
    State(state): App,
    Admin(actor_id): Admin,
    Body(body): Body<AdCampaignCreate>,
) -> Result<(http::StatusCode, Json<AdCampaignDto>), ApiError> {
    Ok((
        http::StatusCode::CREATED,
        Json(ads_service::create_campaign(&state.db, actor_id, &body).await?),
    ))
}

/// `PATCH /api/v1/admin/ad-campaigns/{campaign_id}` — also the pause/resume switch.
#[utoipa::path(
    patch,
    path = "/api/v1/admin/ad-campaigns/{campaign_id}",
    tag = "ads",
    security(("bearer" = [])),
    request_body = AdCampaignUpdate,
    params(
        ("campaign_id" = i64, Path, description = "Campaign id"),
    ),
    responses(
        (status = 200, description = "The campaign", body = AdCampaignDto),
        (status = 404, description = "No such campaign", body = ErrorEnvelope),
        (status = 422, description = "Invalid window", body = ErrorEnvelope),
    )
)]
pub async fn update_campaign(
    State(state): App,
    IdParam(campaign_id): IdParam,
    Admin(actor_id): Admin,
    Body(body): Body<AdCampaignUpdate>,
) -> Result<Json<AdCampaignDto>, ApiError> {
    Ok(Json(
        ads_service::update_campaign(&state.db, actor_id, campaign_id, &body).await?,
    ))
}

/// `POST /api/v1/admin/ads/flush` — drain the Redis counters into the campaign rows.
#[utoipa::path(
    post,
    path = "/api/v1/admin/ads/flush",
    tag = "ads",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "What the flush moved", body = AdCountersFlushDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
    )
)]
pub async fn flush_counters(
    State(state): App,
    Admin(_actor): Admin,
) -> Result<Json<AdCountersFlushDto>, ApiError> {
    let mut redis = state.redis.clone();
    Ok(Json(
        ads_service::flush_counters(&state.db, &mut redis).await?,
    ))
}
