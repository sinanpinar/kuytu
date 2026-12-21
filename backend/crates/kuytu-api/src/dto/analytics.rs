//! The analytics wire shapes.
//!
//! The tracker configuration is public by construction: the website id has to appear inside the
//! page for Umami to accept an event, so nothing here is a secret and the endpoint that serves it
//! needs no authentication (ADR-083).

use serde::Serialize;
use utoipa::ToSchema;

/// What the web app needs to render the tracker, or the disabled marker.
#[derive(Debug, Serialize, ToSchema)]
pub struct AnalyticsConfigDto {
    /// `false` means "render no tag at all": every other field is `null`.
    pub enabled: bool,
    pub script_url: Option<String>,
    pub collect_url: Option<String>,
    pub website_id: Option<String>,
}

/// Result of the Umami probe: the script loads **and** the collection endpoint accepted an event.
#[derive(Debug, Serialize, ToSchema)]
pub struct AnalyticsTestDto {
    pub reachable: bool,
    pub pageview_accepted: bool,
    pub message: String,
    pub detail: Option<String>,
}
