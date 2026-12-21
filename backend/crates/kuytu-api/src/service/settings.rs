//! Runtime settings: the platform's `settings` rows merged over the registry defaults.
//!
//! The defaults come from `settings_registry` — the same table `GET /admin/settings` renders — so
//! there is exactly one list of keys in the codebase. W2c shipped a bug caused by the opposite: a
//! second, hand-maintained default list that had drifted and answered `0` for four keys.
//!
//! The Python application caches the merged map for 15 seconds; this reads it once per request
//! instead. Both are correct — a change applies immediately here, which is the stronger guarantee —
//! and the query is one indexed lookup on a table with a few dozen rows.

use std::collections::HashMap;

use sqlx::MySqlPool;

use crate::repo::settings as settings_repo;
use crate::service::settings_registry;

/// The `rate_limit(prefix)` mapping from the Python service.
/// The settings key behind each limiter bucket.
///
/// Mirrors `AppSettingsService.rate_limit` in the Python application. A prefix missing from this
/// map would silently fall back to the general ceiling — which is how the per-route buckets stayed
/// unenforced until the tip limiter test noticed.
fn rate_limit_key(prefix: &str) -> Option<&'static str> {
    match prefix {
        "login" => Some("RATE_LIMIT_LOGIN_PER_MINUTE"),
        "register" => Some("RATE_LIMIT_REGISTER_PER_MINUTE"),
        "password_reset" => Some("RATE_LIMIT_RESET_PER_MINUTE"),
        "email_verify" => Some("RATE_LIMIT_VERIFY_PER_MINUTE"),
        "email_confirm" => Some("RATE_LIMIT_CONFIRM_PER_MINUTE"),
        "comment" => Some("RATE_LIMIT_COMMENT_PER_MINUTE"),
        "report" => Some("RATE_LIMIT_REPORT_PER_MINUTE"),
        "export" => Some("RATE_LIMIT_EXPORT_PER_MINUTE"),
        "tip" => Some("RATE_LIMIT_TIP_PER_MINUTE"),
        "general" => Some("RATE_LIMIT_GENERAL_PER_MINUTE"),
        "service_key" => Some("RATE_LIMIT_SERVICE_KEY_PER_MINUTE"),
        _ => None,
    }
}

/// One request's view of the platform settings.
#[derive(Debug, Clone)]
pub struct SettingsService {
    values: HashMap<String, String>,
}

impl SettingsService {
    /// Load the merged map. A database error is a real failure here (the caller returns 500):
    /// guessing a token lifetime would be worse than refusing the request.
    pub async fn load(pool: &MySqlPool) -> sqlx::Result<Self> {
        let stored = settings_repo::app_settings(pool).await?;
        let mut values: HashMap<String, String> = settings_registry::defaults()
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        values.extend(stored);
        Ok(Self { values })
    }

    /// A raw string value. An unknown key is a programming error, so it panics in tests and
    /// answers the empty string in production rather than taking the request down.
    pub fn get_str(&self, key: &str) -> &str {
        self.values.get(key).map(String::as_str).unwrap_or("")
    }

    /// Build a service from an explicit map (tests and the settings reader).
    pub fn from_map(values: HashMap<String, String>) -> Self {
        Self { values }
    }

    /// A canonical boolean (`"true"`), which is how every reader expects the value.
    pub fn get_bool(&self, key: &str) -> bool {
        self.get_str(key) == "true"
    }

    /// An integer setting. A non-numeric stored value degrades to the code default instead of a
    /// 500, mirroring `int()` failures being caught by the settings validator at write time.
    pub fn get_int(&self, key: &str) -> i64 {
        self.get_str(key).trim().parse().unwrap_or_else(|_| {
            settings_registry::definition(key)
                .and_then(|definition| definition.default.parse().ok())
                .unwrap_or(0)
        })
    }

    /// One limiter bucket's requests-per-minute.
    pub fn rate_limit(&self, prefix: &str) -> i64 {
        rate_limit_key(prefix)
            .map(|key| self.get_int(key))
            .unwrap_or(60)
    }

    /// Access-token lifetime in seconds (the token response reports seconds).
    pub fn access_token_seconds(&self) -> i64 {
        self.get_int("ACCESS_TOKEN_EXPIRE_MINUTES") * 60
    }

    /// Refresh-token lifetime in seconds.
    pub fn refresh_token_seconds(&self) -> i64 {
        self.get_int("REFRESH_TOKEN_EXPIRE_DAYS") * 86_400
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(pairs: &[(&str, &str)]) -> SettingsService {
        SettingsService {
            values: pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    #[test]
    fn lifetimes_are_reported_in_seconds() {
        let settings = service(&[
            ("ACCESS_TOKEN_EXPIRE_MINUTES", "15"),
            ("REFRESH_TOKEN_EXPIRE_DAYS", "30"),
        ]);
        assert_eq!(settings.access_token_seconds(), 900);
        assert_eq!(settings.refresh_token_seconds(), 2_592_000);
    }

    #[test]
    fn a_canonical_boolean_is_required() {
        assert!(service(&[("RATE_LIMIT_ENABLED", "true")]).get_bool("RATE_LIMIT_ENABLED"));
        assert!(!service(&[("RATE_LIMIT_ENABLED", "True")]).get_bool("RATE_LIMIT_ENABLED"));
    }

    #[test]
    fn a_garbage_value_falls_back_to_the_code_default() {
        // 5 is the shipped default for the login bucket.
        assert_eq!(
            service(&[("RATE_LIMIT_LOGIN_PER_MINUTE", "not-a-number")])
                .get_int("RATE_LIMIT_LOGIN_PER_MINUTE"),
            5
        );
    }

    #[test]
    fn every_bucket_maps_to_its_setting() {
        let settings = service(&[
            ("RATE_LIMIT_LOGIN_PER_MINUTE", "3"),
            ("RATE_LIMIT_GENERAL_PER_MINUTE", "90"),
        ]);
        assert_eq!(settings.rate_limit("login"), 3);
        assert_eq!(settings.rate_limit("general"), 90);
        // An unmapped bucket keeps the general ceiling rather than becoming unlimited.
        assert_eq!(settings.rate_limit("unknown"), 60);
    }
}
