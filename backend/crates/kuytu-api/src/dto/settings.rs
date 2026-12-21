//! The admin settings wire shapes.
//!
//! Field order matches `AppSettingResponse` in `app/schemas/app_settings.py`; a reorder is an API
//! change because the panel and the conformance suite compare the keys.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::service::settings_registry::SettingDefinition;

/// One registry entry as the panel may see it.
#[derive(Debug, Serialize, ToSchema)]
pub struct SettingEntryDto {
    pub key: String,
    pub group: String,
    pub kind: String,
    pub label: String,
    pub description: String,
    /// The current value; `null` for a secret (there are none in this registry any more).
    pub value: Option<String>,
    /// The documented default, which an explicit `null` restores.
    pub default: Option<String>,
    /// Always `null` here: a relay credential is an integration, not a platform setting.
    pub secret: Option<SecretDto>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub choices: Vec<String>,
}

/// A saved secret as the panel may see it: never the plaintext.
#[derive(Debug, Serialize, ToSchema)]
pub struct SecretDto {
    pub configured: bool,
    pub masked: Option<String>,
}

impl SettingEntryDto {
    pub fn from_definition(definition: &SettingDefinition, current: &str) -> Self {
        let secret = definition.secret.then(|| SecretDto {
            configured: !current.is_empty(),
            masked: if current.is_empty() {
                None
            } else {
                // The last four characters only, so a saved value is recognisable without
                // being disclosed.
                let tail: String = current
                    .chars()
                    .rev()
                    .take(4)
                    .collect::<Vec<char>>()
                    .into_iter()
                    .rev()
                    .collect();
                Some(format!("••••{tail}"))
            },
        });

        Self {
            key: definition.key.to_owned(),
            group: definition.group.to_owned(),
            kind: definition.kind.to_owned(),
            label: definition.label.to_owned(),
            description: definition.description.to_owned(),
            value: if definition.secret {
                None
            } else {
                Some(current.to_owned())
            },
            default: if definition.secret {
                None
            } else {
                Some(definition.default.to_owned())
            },
            secret,
            min: definition.min,
            max: definition.max,
            choices: definition
                .choices
                .iter()
                .map(|choice| (*choice).to_owned())
                .collect(),
        }
    }
}

/// `GET`/`PUT /admin/settings` answer.
#[derive(Debug, Serialize, ToSchema)]
pub struct SettingsResponse {
    pub settings: Vec<SettingEntryDto>,
}

/// The partial update: canonical strings; `null` resets a key to its documented default.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SettingsUpdate {
    pub values: HashMap<String, Option<String>>,
}
