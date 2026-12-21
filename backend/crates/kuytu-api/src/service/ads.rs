//! Ads: placements, campaigns, delivery and the Redis-buffered counters.
//!
//! Delivery rules: an active subscriber never receives ads (`204`), and a campaign is eligible while
//! it is active, inside its flight window and below its limits (`0` = unlimited) — with the buffered
//! counters counted, so a campaign that has already spent its budget cannot be delivered one extra
//! time just because the flush has not run yet.
//!
//! Counters are `INCR`-ed in Redis and flushed into the campaign rows by `POST /admin/ads/flush` (or
//! the worker). Without Redis they are written straight to the row, so they are never lost.

use kuytu_core::error::ApiError;
use redis::AsyncCommands;
use serde::Deserialize;
use serde_json::json;
use sqlx::MySqlPool;

use crate::dto::ads::{
    AdCampaignCreate, AdCampaignDto, AdCampaignUpdate, AdClickDto, AdCountersFlushDto, AdDto,
    AdPlacementCreate, AdPlacementDto, AdPlacementUpdate, AdSlotDto,
};
use crate::repo::ads as ads_repo;
use crate::service::ads_network;
use crate::service::settings::SettingsService;
use crate::service::validation;

/// The comma-separated keys of the buffered counter set.
const PENDING_KEY: &str = "ad_counters:pending";
const IMPRESSIONS_PREFIX: &str = "ad_impressions";
const CLICKS_PREFIX: &str = "ad_clicks";

/// One slot in the wire shape.
fn placement_dto(row: &ads_repo::PlacementRow) -> AdPlacementDto {
    // The panel prints these, so they come from the same table `slots()` builds URLs from.
    let geometry = ads_network::geometry(&row.location);
    AdPlacementDto {
        id: row.id,
        name: row.name.clone(),
        description: row.description.clone(),
        location: row.location.clone(),
        provider: row.provider.clone(),
        zone_id: row.zone_id.clone(),
        zone_id_mobile: row.zone_id_mobile.clone(),
        zone_id_mid: row.zone_id_mid.clone(),
        is_active: row.is_active,
        width: geometry.map(|box_| box_.wide.0),
        height: geometry.map(|box_| box_.wide.1),
        width_mid: geometry.and_then(|box_| box_.mid.map(|mid| mid.0)),
        height_mid: geometry.and_then(|box_| box_.mid.map(|mid| mid.1)),
        width_mobile: geometry.map(|box_| box_.narrow.0),
        height_mobile: geometry.map(|box_| box_.narrow.1),
    }
}

/// One campaign in the wire shape.
fn campaign_dto(row: &ads_repo::CampaignRow) -> AdCampaignDto {
    AdCampaignDto {
        id: row.id,
        title: row.title.clone(),
        placement_id: row.placement_id,
        target_url: row.target_url.clone(),
        text_html: row.text_html.clone(),
        impression_limit: row.impression_limit,
        click_limit: row.click_limit,
        impressions_count: row.impressions_count,
        clicks_count: row.clicks_count,
        starts_at: row.starts_at.map(|value| value.to_string()),
        ends_at: row.ends_at.map(|value| value.to_string()),
        is_active: row.is_active,
        created_at: row.created_at.to_string(),
        updated_at: row.updated_at.to_string(),
    }
}

/// Parse an ISO timestamp from a request body.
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
    Err(ApiError::validation(
        "Input should be a valid datetime, invalid datetime separator, expected `T`, `t` or ` `",
    )
    .with_field(field))
}

// ── Placements (admin) ─────────────────────────────────────────────────────

/// `GET /admin/ad-placements`.
pub async fn placements(
    pool: &MySqlPool,
    active_only: bool,
) -> Result<Vec<AdPlacementDto>, ApiError> {
    ads_repo::ensure_default_placements(pool)
        .await
        .map_err(ApiError::internal)?;
    let rows = ads_repo::placements(pool, active_only)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows.iter().map(placement_dto).collect())
}

/// `POST /admin/ad-placements`.
pub async fn create_placement(
    pool: &MySqlPool,
    actor_id: i64,
    body: &AdPlacementCreate,
) -> Result<AdPlacementDto, ApiError> {
    if !body.name.chars().all(|character| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
    }) || body.name.is_empty()
    {
        return Err(
            ApiError::validation("String should match pattern '^[a-z0-9_]+$'").with_field("name"),
        );
    }
    // The geometry table is the one definition of a valid location (ADR-133), so a new placement is
    // one row there rather than a second list that drifts from it.
    if ads_network::geometry(&body.location).is_none() {
        return Err(
            ApiError::validation("String should match a known ad placement location")
                .with_field("location"),
        );
    }
    let existing = ads_repo::placements(pool, false)
        .await
        .map_err(ApiError::internal)?;
    if existing.iter().any(|row| row.name == body.name) {
        return Err(
            ApiError::conflict("An ad placement with this name already exists")
                .with_code("AD_PLACEMENT_TAKEN"),
        );
    }
    let description = match body.description.as_deref() {
        Some(value) => Some(
            validation::sanitize_line(value)
                .map_err(|message| ApiError::validation(message).with_field("description"))?,
        ),
        None => None,
    };
    let row = ads_repo::create_placement(
        pool,
        &body.name,
        description.as_deref(),
        &body.location,
        body.is_active,
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "ad_placement_create",
        "ad_placement",
        row.id,
        &json!({ "name": row.name }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(placement_dto(&row))
}

/// `PATCH /admin/ad-placements/{id}`.
pub async fn update_placement(
    pool: &MySqlPool,
    actor_id: i64,
    placement_id: i64,
    body: &AdPlacementUpdate,
) -> Result<AdPlacementDto, ApiError> {
    let current = ads_repo::placement(pool, placement_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Ad placement"))?;
    if let Some(location) = body.location.as_deref()
        && ads_network::geometry(location).is_none()
    {
        return Err(
            ApiError::validation("String should match a known ad placement location")
                .with_field("location"),
        );
    }
    let description = match body.description.as_ref() {
        None => None,
        Some(None) => Some(None),
        Some(Some(value)) => Some(Some(
            validation::sanitize_line(value)
                .map_err(|message| ApiError::validation(message).with_field("description"))?,
        )),
    };

    // A slot whose provider and zone do not form a usable pair is refused at **write** time, so the
    // failure lands on the operator's form instead of on a reader's page.
    let provider = match body.provider.as_ref() {
        None => None,
        Some(None) => Some(None),
        Some(Some(value)) => {
            let cleaned = validation::sanitize_line(value)
                .map_err(|message| ApiError::validation(message).with_field("provider"))?;
            if !ads_network::PROVIDERS.contains(&cleaned.as_str()) {
                return Err(ApiError::validation(format!(
                    "Unknown ad provider; expected one of: {}",
                    ads_network::PROVIDERS.join(", ")
                ))
                .with_field("provider"));
            }
            Some(Some(cleaned))
        }
    };

    // Zone validation needs the provider that will be in force **after** this edit: the incoming one
    // if the request names it, otherwise whatever the row already carries. Validating against the
    // stored value would accept a zone the new provider cannot use.
    let effective_provider = match &provider {
        Some(value) => value.as_deref(),
        None => current.provider.as_deref(),
    }
    .unwrap_or("");
    let zone_id = zone_edit(body.zone_id.as_ref(), effective_provider, "zone_id")?;
    let zone_id_mobile = zone_edit(
        body.zone_id_mobile.as_ref(),
        effective_provider,
        "zone_id_mobile",
    )?;
    let zone_id_mid = zone_edit(body.zone_id_mid.as_ref(), effective_provider, "zone_id_mid")?;
    let row = ads_repo::update_placement(
        pool,
        placement_id,
        &ads_repo::PlacementEdit {
            description: description.as_ref().map(|value| value.as_deref()),
            location: body.location.as_deref(),
            provider: provider.as_ref().map(|value| value.as_deref()),
            zone_id: zone_id.as_ref().map(|value| value.as_deref()),
            zone_id_mobile: zone_id_mobile.as_ref().map(|value| value.as_deref()),
            zone_id_mid: zone_id_mid.as_ref().map(|value| value.as_deref()),
            is_active: body.is_active,
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Ad placement"))?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "ad_placement_update",
        "ad_placement",
        placement_id,
        &json!({}),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(placement_dto(&row))
}

/// Validate one optional zone field against the provider that will be in force.
///
/// `None` = the request did not mention it; `Some(None)` = clear it. An empty string is stored as
/// `NULL`, because "no zone" and "the empty zone" must not be two different states on the row.
fn zone_edit(
    value: Option<&Option<String>>,
    provider: &str,
    field: &str,
) -> Result<Option<Option<String>>, ApiError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let Some(raw) = value.as_deref() else {
        return Ok(Some(None));
    };
    let cleaned = ads_network::validate_zone(raw, provider)
        .map_err(|message| ApiError::validation(message).with_field(field))?;
    Ok(Some(if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }))
}

// ── Campaigns (admin) ──────────────────────────────────────────────────────

/// `GET /admin/ad-campaigns`, with the number the same filter matches.
pub async fn campaigns(
    pool: &MySqlPool,
    placement_id: Option<i64>,
    skip: u64,
    limit: u64,
) -> Result<(Vec<AdCampaignDto>, i64), ApiError> {
    ads_repo::ensure_default_placements(pool)
        .await
        .map_err(ApiError::internal)?;
    let filters = ads_repo::CampaignFilters { placement_id };
    let rows = ads_repo::campaigns(pool, &filters, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = ads_repo::campaigns_total(pool, &filters)
        .await
        .map_err(ApiError::internal)?;
    let items: Vec<AdCampaignDto> = rows.iter().map(campaign_dto).collect();
    Ok((items, total))
}

/// The shared create/update validation.
fn validate_window(
    starts_at: Option<chrono::NaiveDateTime>,
    ends_at: Option<chrono::NaiveDateTime>,
) -> Result<(), ApiError> {
    if let (Some(starts), Some(ends)) = (starts_at, ends_at)
        && ends <= starts
    {
        return Err(
            ApiError::validation("The campaign end date must be after the start date")
                .with_field("ends_at"),
        );
    }
    Ok(())
}

/// `POST /admin/ad-campaigns`.
pub async fn create_campaign(
    pool: &MySqlPool,
    actor_id: i64,
    body: &AdCampaignCreate,
) -> Result<AdCampaignDto, ApiError> {
    ads_repo::placement(pool, body.placement_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Ad placement"))?;
    let title = validation::sanitize_line(&body.title)
        .map_err(|message| ApiError::validation(message).with_field("title"))?;
    if title.is_empty() || title.chars().count() > 150 {
        return Err(
            ApiError::validation("String should have at most 150 characters").with_field("title"),
        );
    }
    let target_url = validation::sanitize_url(&body.target_url)
        .map_err(|message| ApiError::validation(message).with_field("target_url"))?;
    let text_html = validation::sanitize_html_fragment(&body.text_html)
        .map_err(|message| ApiError::validation(message).with_field("text_html"))?;
    let starts_at = timestamp(body.starts_at.as_deref(), "starts_at")?;
    let ends_at = timestamp(body.ends_at.as_deref(), "ends_at")?;
    validate_window(starts_at, ends_at)?;

    let row = ads_repo::create_campaign(
        pool,
        &title,
        body.placement_id,
        &target_url,
        &text_html,
        body.impression_limit,
        body.click_limit,
        starts_at,
        ends_at,
        body.is_active,
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "ad_campaign_create",
        "ad_campaign",
        row.id,
        &json!({ "title": row.title, "placement_id": row.placement_id }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(campaign_dto(&row))
}

/// `PATCH /admin/ad-campaigns/{id}` — also the pause/resume switch.
pub async fn update_campaign(
    pool: &MySqlPool,
    actor_id: i64,
    campaign_id: i64,
    body: &AdCampaignUpdate,
) -> Result<AdCampaignDto, ApiError> {
    let campaign = ads_repo::campaign(pool, campaign_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Ad campaign"))?;
    if let Some(placement_id) = body.placement_id {
        ads_repo::placement(pool, placement_id)
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(|| ApiError::not_found("Ad placement"))?;
    }
    let starts_at = match body.starts_at.as_deref() {
        Some(value) => Some(timestamp(Some(value), "starts_at")?),
        None => None,
    };
    let ends_at = match body.ends_at.as_deref() {
        Some(value) => Some(timestamp(Some(value), "ends_at")?),
        None => None,
    };
    validate_window(
        starts_at.flatten().or(campaign.starts_at),
        ends_at.flatten().or(campaign.ends_at),
    )?;
    let title = match body.title.as_deref() {
        Some(value) => Some(
            validation::sanitize_line(value)
                .map_err(|message| ApiError::validation(message).with_field("title"))?,
        ),
        None => None,
    };
    let target_url = match body.target_url.as_deref() {
        Some(value) => Some(
            validation::sanitize_url(value)
                .map_err(|message| ApiError::validation(message).with_field("target_url"))?,
        ),
        None => None,
    };
    let text_html = match body.text_html.as_deref() {
        Some(value) => Some(
            validation::sanitize_html_fragment(value)
                .map_err(|message| ApiError::validation(message).with_field("text_html"))?,
        ),
        None => None,
    };
    let row = ads_repo::update_campaign(
        pool,
        campaign_id,
        &ads_repo::CampaignChanges {
            title: title.as_deref(),
            placement_id: body.placement_id,
            target_url: target_url.as_deref(),
            text_html: text_html.as_deref(),
            impression_limit: body.impression_limit,
            click_limit: body.click_limit,
            starts_at,
            ends_at,
            is_active: body.is_active,
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Ad campaign"))?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "ad_campaign_update",
        "ad_campaign",
        campaign_id,
        &json!({}),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(campaign_dto(&row))
}

// ── Delivery ───────────────────────────────────────────────────────────────

/// True when this viewer must not see ads (subscriber, or the ad system is disabled).
pub async fn is_ad_free(
    pool: &MySqlPool,
    settings: &SettingsService,
    user_id: Option<i64>,
) -> Result<bool, ApiError> {
    if !settings.get_bool("ADS_ENABLED") {
        return Ok(true);
    }
    let Some(user_id) = user_id else {
        return Ok(false);
    };
    let subscription = crate::repo::monetization::active_subscription(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(subscription.is_some())
}

/// Buffered `(impressions, clicks)` of one campaign from Redis.
async fn pending_counts(
    redis: &mut ::redis::aio::ConnectionManager,
    campaign_id: i64,
) -> (i64, i64) {
    let keys = [
        format!("{IMPRESSIONS_PREFIX}:{campaign_id}"),
        format!("{CLICKS_PREFIX}:{campaign_id}"),
    ];
    let values: Result<Vec<Option<i64>>, _> =
        ::redis::cmd("MGET").arg(&keys).query_async(redis).await;
    match values {
        Ok(values) => (
            values.first().copied().flatten().unwrap_or(0),
            values.get(1).copied().flatten().unwrap_or(0),
        ),
        Err(_) => (0, 0),
    }
}

/// `INCR` one buffered counter; `false` when Redis is unavailable.
async fn increment(
    redis: &mut ::redis::aio::ConnectionManager,
    kind: &str,
    campaign_id: i64,
) -> bool {
    let prefix = if kind == "impressions" {
        IMPRESSIONS_PREFIX
    } else {
        CLICKS_PREFIX
    };
    let key = format!("{prefix}:{campaign_id}");
    let member = format!("{kind}:{campaign_id}");
    let result: Result<(), _> = redis.incr(&key, 1i64).await.map(|_: i64| ());
    if result.is_err() {
        return false;
    }
    let _: Result<i64, _> = redis.sadd(PENDING_KEY, &member).await;
    true
}

/// `GET /ads` — up to `limit` creatives, or `None` meaning "do not advertise to this viewer".
///
/// The two empty answers are **not** the same thing, and collapsing them was a defect (ADR-127):
///
/// - `None` → the route answers **`204`**: an active subscriber, `ADS_ENABLED` off, or a slot an
///   operator switched off. The reader must see no advertising at all, **including the third-party
///   network**, which the client is told by the status code rather than by an empty list.
/// - `Some(vec![])` → the slot is on but no campaign happens to be eligible; that is exactly the
///   case a network fills, so it stays a `200` with an empty list.
///
/// `is_active` on the placement is enforced here. Before ADR-129 it was stored and never read, so an
/// operator could switch a slot off in the panel and watch it keep serving.
pub async fn get_ads(
    pool: &MySqlPool,
    settings: &SettingsService,
    redis: &mut ::redis::aio::ConnectionManager,
    user_id: Option<i64>,
    placement: Option<&str>,
    limit: i64,
) -> Result<Option<Vec<AdDto>>, ApiError> {
    if is_ad_free(pool, settings, user_id).await? {
        return Ok(None);
    }
    let wanted = limit.clamp(1, settings.get_int("AD_MAX_PER_REQUEST").max(1));
    ads_repo::ensure_default_placements(pool)
        .await
        .map_err(ApiError::internal)?;

    let slots = match placement {
        None => ads_repo::placements(pool, true)
            .await
            .map_err(ApiError::internal)?,
        Some(value) => {
            let slot = ads_repo::placement_by_location_or_name(pool, value)
                .await
                .map_err(ApiError::internal)?
                .ok_or_else(|| ApiError::not_found("Ad placement"))?;
            if !slot.is_active {
                return Ok(None);
            }
            vec![slot]
        }
    };

    let now = chrono::Utc::now().naive_utc();
    let mut ads: Vec<AdDto> = Vec::new();
    for slot in slots {
        if ads.len() as i64 >= wanted {
            break;
        }
        let campaigns = ads_repo::eligible_campaigns(pool, slot.id, now)
            .await
            .map_err(ApiError::internal)?;
        for campaign in campaigns {
            if ads.len() as i64 >= wanted {
                break;
            }
            let (buffered_impressions, _) = pending_counts(redis, campaign.id).await;
            if campaign.impression_limit > 0
                && campaign.impressions_count + buffered_impressions >= campaign.impression_limit
            {
                continue;
            }
            record_impression(pool, redis, campaign.id).await;
            ads.push(AdDto {
                campaign_id: campaign.id,
                title: campaign.title.clone(),
                text_html: campaign.text_html.clone(),
                target_url: campaign.target_url.clone(),
                placement: slot.location.clone(),
            });
        }
    }
    Ok(Some(ads))
}

/// `GET /slots` — the network slots a page may render, with their frame URLs already built.
///
/// Deliberately independent of the viewer: this is **configuration**, not delivery. Whether a given
/// reader may be advertised to is answered by `GET /ads` (which answers `204`), and the client keeps
/// rendering nothing in that case. Separating the two is what lets the client cache the slot list
/// without ever caching a decision about a person.
pub async fn slots(pool: &MySqlPool) -> Result<Vec<AdSlotDto>, ApiError> {
    ads_repo::ensure_default_placements(pool)
        .await
        .map_err(ApiError::internal)?;
    let rows = ads_repo::placements(pool, true)
        .await
        .map_err(ApiError::internal)?;

    let mut slots = Vec::new();
    // One entry per location. `ad_placements` has no unique key on `location`, and the client keys
    // this list by location, so two rows for one place would make "which zone filled the sidebar?"
    // depend on array order. The first **servable** row wins, which is the lowest id — the same row
    // `placement_by_location_or_name` already answers for delivery.
    let mut claimed: Vec<String> = Vec::new();
    for row in rows {
        if claimed.contains(&row.location) {
            continue;
        }
        let Some(provider) = row.provider.as_deref().filter(|value| !value.is_empty()) else {
            continue;
        };
        let Some(geometry) = ads_network::geometry(&row.location) else {
            continue;
        };
        let (width, height) = geometry.wide;
        let (width_mobile, height_mobile) = geometry.narrow;
        // The wide zone is what makes the slot servable at all, so a slot without one is off.
        let Some(src) = row
            .zone_id
            .as_deref()
            .and_then(|zone| ads_network::iframe_src(provider, zone, width, height))
        else {
            continue;
        };
        // The middle box (the 728 step of a 900 → 728 → 300 band, ADR-135), when the placement has
        // one and the operator filled its zone. Built from the **middle** geometry, never the wide
        // one: the vendor answers the size it is asked for.
        let (width_mid, height_mid, src_mid) = match geometry.mid {
            Some((mid_width, mid_height)) => {
                let src_mid = row.zone_id_mid.as_deref().and_then(|zone| {
                    ads_network::iframe_src(provider, zone, mid_width, mid_height)
                });
                (Some(mid_width), Some(mid_height), src_mid)
            }
            None => (None, None, None),
        };
        // Built from the **narrow** box. The vendor answers the size it is asked for, so reusing the
        // wide one here would ask a 300×100 phone zone for a 728×90 creative and get nothing back.
        let src_mobile = row
            .zone_id_mobile
            .as_deref()
            .and_then(|zone| ads_network::iframe_src(provider, zone, width_mobile, height_mobile));
        claimed.push(row.location.clone());
        slots.push(AdSlotDto {
            location: row.location,
            provider: provider.to_owned(),
            width,
            height,
            width_mid,
            height_mid,
            width_mobile,
            height_mobile,
            wide_min_viewport: geometry.wide_min_viewport.unwrap_or(0),
            src,
            src_mid,
            src_mobile,
        });
    }
    Ok(slots)
}

/// Count one impression (Redis buffer, row fallback without Redis).
async fn record_impression(
    pool: &MySqlPool,
    redis: &mut ::redis::aio::ConnectionManager,
    campaign_id: i64,
) {
    if !increment(redis, "impressions", campaign_id).await {
        let _ = ads_repo::add_counters(pool, campaign_id, 1, 0).await;
    }
}

/// `POST /ads/{id}/click` — count one click, honouring the click limit.
pub async fn record_click(
    pool: &MySqlPool,
    redis: &mut ::redis::aio::ConnectionManager,
    campaign_id: i64,
) -> Result<AdClickDto, ApiError> {
    let campaign = ads_repo::campaign(pool, campaign_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.is_active)
        .ok_or_else(|| ApiError::not_found("Ad campaign"))?;
    let (_, buffered_clicks) = pending_counts(redis, campaign_id).await;
    if campaign.click_limit > 0 && campaign.clicks_count + buffered_clicks >= campaign.click_limit {
        return Err(ApiError::conflict("This campaign reached its click limit")
            .with_code("AD_LIMIT_REACHED"));
    }
    if !increment(redis, "clicks", campaign_id).await {
        ads_repo::add_counters(pool, campaign_id, 0, 1)
            .await
            .map_err(ApiError::internal)?;
    }
    Ok(AdClickDto {
        campaign_id,
        recorded: true,
    })
}

/// `POST /admin/ads/flush` — move every buffered counter into its campaign row.
pub async fn flush_counters(
    pool: &MySqlPool,
    redis: &mut ::redis::aio::ConnectionManager,
) -> Result<AdCountersFlushDto, ApiError> {
    let members: Vec<String> = redis.smembers(PENDING_KEY).await.unwrap_or_default();
    let mut impressions: std::collections::BTreeMap<i64, i64> = Default::default();
    let mut clicks: std::collections::BTreeMap<i64, i64> = Default::default();
    for member in members {
        let Some((kind, raw_id)) = member.split_once(':') else {
            continue;
        };
        let Ok(campaign_id) = raw_id.parse::<i64>() else {
            continue;
        };
        let prefix = match kind {
            "impressions" => IMPRESSIONS_PREFIX,
            "clicks" => CLICKS_PREFIX,
            _ => continue,
        };
        let key = format!("{prefix}:{campaign_id}");
        let value: Result<Option<i64>, _> = ::redis::cmd("GETDEL")
            .arg(&key)
            .query_async(&mut *redis)
            .await;
        let _: Result<i64, _> = redis.srem(PENDING_KEY, &member).await;
        if let Ok(Some(count)) = value {
            let bucket = if kind == "impressions" {
                &mut impressions
            } else {
                &mut clicks
            };
            *bucket.entry(campaign_id).or_insert(0) += count;
        }
    }

    let mut campaign_ids: Vec<i64> = impressions.keys().chain(clicks.keys()).copied().collect();
    campaign_ids.sort_unstable();
    campaign_ids.dedup();
    for campaign_id in &campaign_ids {
        ads_repo::add_counters(
            pool,
            *campaign_id,
            impressions.get(campaign_id).copied().unwrap_or(0),
            clicks.get(campaign_id).copied().unwrap_or(0),
        )
        .await
        .map_err(ApiError::internal)?;
    }
    Ok(AdCountersFlushDto {
        campaigns_updated: campaign_ids.len() as i64,
        impressions_flushed: impressions.values().sum(),
        clicks_flushed: clicks.values().sum(),
    })
}

/// The `GET /ads` query.
#[derive(Debug, Default, Deserialize)]
pub struct AdsQuery {
    pub placement: Option<String>,
    pub limit: Option<i64>,
}
