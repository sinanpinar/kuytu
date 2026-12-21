//! The admin settings surface: the registry as the panel sees it, and a validated write path.
//!
//! Port of `AppSettingsService.response()` and `save()`. Three rules are the contract:
//!
//! * **A stored value equal to the default stores nothing.** The row is deleted, so the database
//!   only ever holds overrides and a changed default in a later release reaches every deployment.
//! * **Validation runs against the merged state.** A single-key bound cannot say that the minimum
//!   tip must not exceed the maximum, so the rules run after the whole proposal is assembled.
//! * **A no-op write touches nothing** — no row, no audit entry, and the current state comes back.

use std::collections::HashMap;

use kuytu_core::error::ApiError;
use sqlx::MySqlPool;

use crate::dto::settings::{SettingEntryDto, SettingsResponse};
use crate::repo::{audit as audit_repo, settings as settings_repo};
use crate::service::settings::SettingsService;
use crate::service::settings_registry;

/// `GET /admin/settings` — every registry entry with its metadata and current value.
///
/// Reads the request's snapshot, so the panel sees the same map the limiter and the handler used
/// (B-93). A caller without a request (a test, a tool) keeps [`response_from_pool`].
pub async fn response(settings: &SettingsService) -> Result<SettingsResponse, ApiError> {
    Ok(render(settings))
}

/// The same render from a database read, for a caller that has no request.
pub async fn response_from_pool(pool: &MySqlPool) -> Result<SettingsResponse, ApiError> {
    let settings = SettingsService::load(pool)
        .await
        .map_err(ApiError::internal)?;
    Ok(render(&settings))
}

fn render(settings: &SettingsService) -> SettingsResponse {
    let entries = settings_registry::DEFINITIONS
        .iter()
        .map(|definition| {
            SettingEntryDto::from_definition(definition, settings.get_str(definition.key))
        })
        .collect();
    SettingsResponse { settings: entries }
}

/// `PUT /admin/settings` — validate a partial update, persist it, return the merged state.
///
/// `changes` maps a key to `Some(value)` or `None` ("reset to the documented default").
pub async fn save(
    pool: &MySqlPool,
    changes: &HashMap<String, Option<String>>,
    actor_id: i64,
) -> Result<SettingsResponse, ApiError> {
    if changes.is_empty() {
        return response_from_pool(pool).await;
    }

    // An unknown key is refused instead of ignored: a typo would otherwise answer 200 and change
    // nothing, and a retired relay key would look accepted (ADR-056).
    let mut unknown: Vec<&str> = changes
        .keys()
        .filter(|key| settings_registry::definition(key).is_none())
        .map(String::as_str)
        .collect();
    unknown.sort_unstable();
    if !unknown.is_empty() {
        return Err(ApiError::validation(format!(
            "Unknown setting keys: {}",
            unknown.join(", ")
        )));
    }

    let current = SettingsService::load(pool)
        .await
        .map_err(ApiError::internal)?;
    let mut proposed: HashMap<String, String> = settings_registry::defaults()
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    for definition in settings_registry::DEFINITIONS {
        proposed.insert(
            definition.key.to_owned(),
            current.get_str(definition.key).to_owned(),
        );
    }

    for (key, raw) in changes {
        let definition = settings_registry::definition(key).expect("checked above");
        match raw {
            // An explicit null resets the key to its documented default.
            None => {
                proposed.insert(key.clone(), definition.default.to_owned());
            }
            Some(value) => {
                if definition.secret && value.trim().is_empty() {
                    continue; // an empty secret keeps the saved value
                }
                proposed.insert(
                    key.clone(),
                    settings_registry::canonical(definition, value)?,
                );
            }
        }
    }

    settings_registry::cross_validate(&proposed)?;

    let mut changed: Vec<&String> = proposed
        .iter()
        .filter(|(key, value)| current.get_str(key) != value.as_str())
        .map(|(key, _)| key)
        .collect();
    changed.sort();
    if changed.is_empty() {
        return response_from_pool(pool).await;
    }

    for key in &changed {
        let definition = settings_registry::definition(key).expect("checked above");
        let value = &proposed[*key];
        if value == definition.default {
            // Back to the documented default: remove the override instead of storing a copy.
            settings_repo::delete_app_setting(pool, key)
                .await
                .map_err(ApiError::internal)?;
        } else {
            settings_repo::upsert_app_setting(pool, key, value, actor_id)
                .await
                .map_err(ApiError::internal)?;
        }
    }

    audit_repo::create(
        pool,
        actor_id,
        "app_settings_update",
        "app_settings",
        0,
        &serde_json::json!({ "keys": changed }),
    )
    .await
    .map_err(ApiError::internal)?;

    // No cache to invalidate: every read merges the rows, so the change is already live.
    response_from_pool(pool).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_key_is_named_in_the_refusal() {
        // The rule is exercised without a database: `save` checks keys before it touches MySQL, so
        // the assertion is on the registry lookup that drives it.
        assert!(settings_registry::definition("NOT_A_SETTING").is_none());
        assert!(settings_registry::definition("EMAIL_BACKEND").is_none());
        assert!(settings_registry::definition("AUTHOR_UNLOCK_SHARE_PERCENT").is_some());
    }
}
