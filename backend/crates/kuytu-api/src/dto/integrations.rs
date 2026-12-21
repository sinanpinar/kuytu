//! The integration-settings wire shapes.
//!
//! Field order matches `IntegrationSettingsResponse` in `app/schemas/integrations.py`; a reorder is
//! an API change because the panel and the conformance suite compare the keys.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// A saved secret as the panel may see it: never the plaintext.
#[derive(Debug, Serialize, ToSchema)]
pub struct SecretDto {
    pub configured: bool,
    pub masked: Option<String>,
}

impl SecretDto {
    /// `configured` plus the last four characters, which is enough to recognise a value without
    /// disclosing it.
    pub fn from_value(value: &str) -> Self {
        if value.is_empty() {
            return Self {
                configured: false,
                masked: None,
            };
        }
        let tail: String = value
            .chars()
            .rev()
            .take(4)
            .collect::<Vec<char>>()
            .into_iter()
            .rev()
            .collect();
        Self {
            configured: true,
            masked: Some(format!("••••{tail}")),
        }
    }

    /// A secret the addressed service does not have.
    pub fn absent() -> Self {
        Self {
            configured: false,
            masked: None,
        }
    }
}

/// One integration as the panel may see it.
#[derive(Debug, Serialize, ToSchema)]
pub struct IntegrationDto {
    pub service: String,
    pub enabled: bool,
    pub base_url: Option<String>,
    pub ipn_callback_url: Option<String>,
    pub api_key: SecretDto,
    pub webhook_secret: SecretDto,
    pub password: SecretDto,
    pub webhook_urls: HashMap<String, String>,
    pub delivery_max_attempts: Option<i64>,
    pub delivery_batch_size: Option<i64>,
    pub delivery_timeout_seconds: Option<i64>,
    pub request_timeout_seconds: Option<i64>,
    pub host: Option<String>,
    pub port: Option<i64>,
    pub username: Option<String>,
    pub from_email: Option<String>,
    /// Umami only: the website the tracker reports into.
    pub website_id: Option<String>,
    /// Umami only: where the tracker posts; `null` means the provider's own default.
    pub collect_url: Option<String>,
}

/// Result of a connection probe.
#[derive(Debug, Serialize, ToSchema)]
pub struct ConnectionTestDto {
    pub service: String,
    pub connected: bool,
    pub message: String,
    pub detail: Option<String>,
    /// Umami only: `true` when a real pageview was accepted by the collection endpoint.
    /// `null` for the probes that can only prove a TCP connection.
    pub pageview_accepted: Option<bool>,
}

/// Result of sending one test message through the relay.
#[derive(Debug, Serialize, ToSchema)]
pub struct EmailTestDto {
    pub delivered: bool,
    pub message: String,
}

/// A partial update of one integration.
///
/// `enabled` is required and every other field is optional: the same body serves all three
/// services, and the service layer writes only the keys that belong to the addressed one. A secret
/// is write-only — an omitted or blank value keeps the saved one.
#[derive(Debug, Deserialize, ToSchema)]
pub struct IntegrationUpdate {
    pub enabled: bool,
    #[serde(default)]
    pub base_url: Option<String>,
    /// `""` is the documented way to *clear* the callback URL ("use the account-level URL").
    #[serde(default)]
    pub ipn_callback_url: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub webhook_secret: Option<String>,
    #[serde(default)]
    pub webhook_urls: Option<HashMap<String, String>>,
    #[serde(default)]
    pub delivery_max_attempts: Option<i64>,
    #[serde(default)]
    pub delivery_batch_size: Option<i64>,
    #[serde(default)]
    pub delivery_timeout_seconds: Option<i64>,
    #[serde(default)]
    pub request_timeout_seconds: Option<i64>,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub port: Option<i64>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub from_email: Option<String>,
    /// Umami only. Not a secret: it ships inside every page.
    #[serde(default)]
    pub website_id: Option<String>,
    /// Umami only. `""` clears it and returns to the provider's default collection host.
    #[serde(default)]
    pub collect_url: Option<String>,
}
