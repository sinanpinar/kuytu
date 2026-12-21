//! Ad wire shapes: slots, campaigns, the delivered creative and the counter flush.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// One ad slot in the client UI.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdPlacementDto {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub location: String,
    /// The third-party network filling this slot, or `null` for none.
    pub provider: Option<String>,
    /// The provider's zone for a wide viewport.
    pub zone_id: Option<String>,
    /// The provider's zone for a narrow viewport; `null` means this slot has no phone zone.
    pub zone_id_mobile: Option<String>,
    /// The provider's zone for the middle box, when the placement has one (the 728 step of a
    /// 900 → 728 → 300 band, ADR-135). `null` means the placement has no middle box.
    pub zone_id_mid: Option<String>,
    pub is_active: bool,
    /// The wide box the server will ask the network for, or `null` for a location this build does
    /// not recognise.
    ///
    /// Published here so the panel can print it: the operator creates the zone in the vendor's own
    /// panel, the vendor answers the size it is asked for, and a zone created at another size
    /// renders nothing. One source — `ads_network::geometry` — instead of a copy in the form that
    /// would drift the first time a box changed (ADR-131).
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// The middle box, when the placement steps down (ADR-135).
    pub width_mid: Option<u32>,
    pub height_mid: Option<u32>,
    /// The phone box, same rule.
    pub width_mobile: Option<u32>,
    pub height_mobile: Option<u32>,
}

/// One renderable slot: everything the page needs and nothing about the vendor it came from.
///
/// The server builds the frame URL, so the client never parses a zone or assembles a URL: it renders
/// `src` at `width`×`height` on a wide viewport, or `src_mobile` at `width_mobile`×`height_mobile`
/// on a narrow one. Since ADR-135 a placement may also carry a **middle** box (`src_mid`), and a
/// viewport floor (`wide_min_viewport`) below which the widest box must not be used even when it
/// would fit — the band is then chosen by measurement, widest first.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AdSlotDto {
    /// The placement name the page passes to `<AdSlot placement=…>`.
    pub location: String,
    /// The network that fills it.
    pub provider: String,
    pub width: u32,
    pub height: u32,
    /// The middle box, when the placement steps down (ADR-135). All three are `Some` together.
    pub width_mid: Option<u32>,
    pub height_mid: Option<u32>,
    /// The box a narrow viewport reserves. The phone creative is built for it, so the client must
    /// reserve this box rather than the wide one to avoid a layout shift when the frame mounts.
    pub width_mobile: u32,
    pub height_mobile: u32,
    /// The viewport width below which the wide box must not be used, even when the container would
    /// fit it. `0` means no floor. Only set where the wide and narrow boxes share a width (ADR-135).
    pub wide_min_viewport: u32,
    /// Framed document for a wide viewport.
    pub src: String,
    /// Framed document for the middle box; `null` when the placement has none.
    pub src_mid: Option<String>,
    /// Framed document for a narrow viewport. `null` means this slot has no phone zone, so it is
    /// hidden below `lg` rather than stretching a wide creative into a 360 px screen.
    pub src_mobile: Option<String>,
}

/// `POST /admin/ad-placements`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AdPlacementCreate {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub location: String,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

/// `PATCH /admin/ad-placements/{id}`.
///
/// A field that is absent is left alone; a field that is present and `null` is **cleared**. That
/// distinction is what lets an operator remove a slot's network without deactivating the slot.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct AdPlacementUpdate {
    #[serde(default, deserialize_with = "some_option")]
    pub description: Option<Option<String>>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default, deserialize_with = "some_option")]
    pub provider: Option<Option<String>>,
    #[serde(default, deserialize_with = "some_option")]
    pub zone_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "some_option")]
    pub zone_id_mobile: Option<Option<String>>,
    #[serde(default, deserialize_with = "some_option")]
    pub zone_id_mid: Option<Option<String>>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

/// Distinguish `"key": null` (clear it) from `"key"` absent (leave it alone).
fn some_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// One campaign in the admin table.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdCampaignDto {
    pub id: i64,
    pub title: String,
    pub placement_id: i64,
    pub target_url: String,
    pub text_html: String,
    pub impression_limit: i64,
    pub click_limit: i64,
    pub impressions_count: i64,
    pub clicks_count: i64,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// `POST /admin/ad-campaigns`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AdCampaignCreate {
    pub title: String,
    pub placement_id: i64,
    pub target_url: String,
    pub text_html: String,
    #[serde(default)]
    pub impression_limit: i64,
    #[serde(default)]
    pub click_limit: i64,
    #[serde(default)]
    pub starts_at: Option<String>,
    #[serde(default)]
    pub ends_at: Option<String>,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

/// `PATCH /admin/ad-campaigns/{id}` — every field optional, so a pause is one key.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct AdCampaignUpdate {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub placement_id: Option<i64>,
    #[serde(default)]
    pub target_url: Option<String>,
    #[serde(default)]
    pub text_html: Option<String>,
    #[serde(default)]
    pub impression_limit: Option<i64>,
    #[serde(default)]
    pub click_limit: Option<i64>,
    #[serde(default)]
    pub starts_at: Option<String>,
    #[serde(default)]
    pub ends_at: Option<String>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

/// One delivered creative (text only).
#[derive(Debug, Serialize, ToSchema)]
pub struct AdDto {
    pub campaign_id: i64,
    pub title: String,
    pub text_html: String,
    pub target_url: String,
    pub placement: String,
}

/// `POST /ads/{id}/click`.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdClickDto {
    pub campaign_id: i64,
    pub recorded: bool,
}

/// `POST /admin/ads/flush`.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdCountersFlushDto {
    pub campaigns_updated: i64,
    pub impressions_flushed: i64,
    pub clicks_flushed: i64,
}

fn default_true() -> bool {
    true
}
