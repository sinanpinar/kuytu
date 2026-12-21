//! Encrypted, per-service settings for the external integrations.
//!
//! Port of `app/services/integration_settings.py`. n8n, NOWPayments and the SMTP relay are the same
//! `settings` rows under different `service` values (ADR-049, ADR-056); the only difference is that
//! `api_key`, `webhook_secret` and `password` are stored as AES-256-GCM ciphertext.
//!
//! Three behaviours are contract:
//!
//! * **A secret is write-only.** `GET` reports `configured` and a four-character mask, never the
//!   value; an omitted or blank value on `PUT` keeps the saved one.
//! * **An undecryptable secret degrades to unset**, with a log line (B-57). A rotated
//!   `SETTINGS_ENCRYPTION_KEY` must not turn every request into a 500.
//! * **Half a configuration is refused at write time.** An enabled n8n without a `base_url`, or an
//!   SMTP relay with a username and no password, is a mistake the panel must catch — not a failure a
//!   reader discovers later.

use std::collections::HashMap;

use kuytu_core::config::Config;
use kuytu_core::crypto::{decrypt_secret, encrypt_secret};
use kuytu_core::error::ApiError;
use sqlx::MySqlPool;

use crate::repo::{audit as audit_repo, settings as settings_repo};

/// Every integration the platform can talk to.
pub const SERVICES: [&str; 4] = ["n8n", "nowpayments", "smtp", "umami"];

/// The n8n webhooks the automation contract names.
pub const N8N_WEBHOOKS: [&str; 5] = [
    "story_submitted",
    "chapter_submitted",
    "report_created",
    "user_report_threshold",
    "story_generation_requested",
];

/// Keys whose value is ciphertext at rest.
pub const SECRET_KEYS: [&str; 3] = ["api_key", "webhook_secret", "password"];

/// True when `service` is one this build knows.
pub fn is_known(service: &str) -> bool {
    SERVICES.contains(&service)
}

/// The documented defaults for one service, as canonical strings.
pub fn defaults(service: &str) -> HashMap<String, String> {
    let mut values: HashMap<String, String> = HashMap::new();
    values.insert("enabled".to_owned(), "false".to_owned());
    match service {
        "n8n" => {
            values.insert("base_url".to_owned(), String::new());
            values.insert("api_key".to_owned(), String::new());
            values.insert("webhook_secret".to_owned(), String::new());
            values.insert("delivery_max_attempts".to_owned(), "8".to_owned());
            values.insert("delivery_batch_size".to_owned(), "50".to_owned());
            values.insert("delivery_timeout_seconds".to_owned(), "10".to_owned());
            for name in N8N_WEBHOOKS {
                values.insert(format!("webhook_{name}"), String::new());
            }
        }
        "nowpayments" => {
            values.insert(
                "base_url".to_owned(),
                "https://api.nowpayments.io".to_owned(),
            );
            values.insert("api_key".to_owned(), String::new());
            values.insert("webhook_secret".to_owned(), String::new());
            values.insert("ipn_callback_url".to_owned(), String::new());
            values.insert("request_timeout_seconds".to_owned(), "15".to_owned());
        }
        "umami" => {
            // The hosted product is the default because it is what an operator signs up for; a
            // self-hosted instance changes the base URL and collects on its own origin.
            values.insert("base_url".to_owned(), "https://cloud.umami.is".to_owned());
            values.insert("website_id".to_owned(), String::new());
            values.insert("collect_url".to_owned(), String::new());
        }
        _ => {
            // smtp
            values.insert("host".to_owned(), String::new());
            values.insert("port".to_owned(), "587".to_owned());
            values.insert("username".to_owned(), String::new());
            values.insert("password".to_owned(), String::new());
            values.insert("from_email".to_owned(), String::new());
        }
    }
    values
}

/// Read one service's merged configuration, decrypting its secrets.
pub async fn values(
    pool: &MySqlPool,
    config: &Config,
    service: &str,
) -> Result<HashMap<String, String>, ApiError> {
    let mut merged = defaults(service);
    for (key, value, is_secret) in settings_repo::service_rows(pool, service)
        .await
        .map_err(ApiError::internal)?
    {
        if !merged.contains_key(&key) {
            // A key this build no longer knows (a downgrade): ignore it instead of failing.
            continue;
        }
        if !is_secret {
            merged.insert(key, value);
            continue;
        }
        if value.is_empty() {
            continue; // an empty stored secret means "not configured"
        }
        match decrypt_secret(&value, &config.encryption_key) {
            Ok(plain) => {
                merged.insert(key, plain);
            }
            Err(error) => {
                tracing::warn!(
                    service = %service,
                    setting = %key,
                    error = %error,
                    "an integration secret could not be decrypted; treating it as unset"
                );
            }
        }
    }
    Ok(merged)
}

/// The rule a `PUT` must satisfy: an *enabled* integration has everything it needs.
///
/// The refusal names the first offending key, so the panel can highlight that input (ADR-058).
/// `require_enabled = false` is used by a probe, which must be able to test a disabled service.
pub fn validate(
    service: &str,
    values: &HashMap<String, String>,
    is_production: bool,
    require_enabled: bool,
) -> Result<(), ApiError> {
    let read = |key: &str| {
        values
            .get(key)
            .map(String::as_str)
            .unwrap_or("")
            .trim()
            .to_owned()
    };

    if require_enabled && !read("enabled").eq_ignore_ascii_case("true") {
        return Ok(());
    }

    if service == "smtp" {
        let missing: Vec<&str> = ["host", "from_email"]
            .into_iter()
            .filter(|key| read(key).is_empty())
            .collect();
        if !missing.is_empty() {
            return Err(ApiError::validation(format!(
                "smtp integration is missing required settings: {}",
                missing.join(", ")
            ))
            .with_field(missing[0]));
        }
        if !read("username").is_empty() && read("password").is_empty() {
            return Err(ApiError::validation(
                "smtp integration needs a password when a username is set \
                 (the relay rejects the login with 535 otherwise)",
            )
            .with_field("password"));
        }
        // A form that never touched the port sends 0 and a typo sends 70000; both used to be
        // stored, and the failure only appeared at send time as a connection error naming nothing
        // (B-87).
        let port_invalid = read("port")
            .parse::<u16>()
            .map(|port| port == 0)
            .unwrap_or(true);
        if port_invalid {
            return Err(
                ApiError::validation("port must be a number between 1 and 65535")
                    .with_field("port"),
            );
        }
        // Checked here rather than at send time: a malformed sender address used to be stored and
        // only surfaced when the first verification mail failed, i.e. during sign-up (B-87).
        if read("from_email")
            .parse::<lettre::message::Mailbox>()
            .is_err()
        {
            return Err(
                ApiError::validation("from_email must be a valid e-mail address")
                    .with_field("from_email"),
            );
        }
        return Ok(());
    }

    if service == "umami" {
        // Analytics needs a tracker host and the id it reports into. There is no secret: the
        // website id is public because it ships inside the page (ADR-083).
        let missing: Vec<&str> = ["base_url", "website_id"]
            .into_iter()
            .filter(|key| read(key).is_empty())
            .collect();
        if !missing.is_empty() {
            return Err(ApiError::validation(format!(
                "umami integration is missing required settings: {}",
                missing.join(", ")
            ))
            .with_field(missing[0]));
        }
        let website_id = read("website_id");
        if website_id.chars().count() > 64 || website_id.contains(char::is_whitespace) {
            return Err(ApiError::validation(
                "website_id must be a single token of at most 64 characters",
            )
            .with_field("website_id"));
        }
        if is_production {
            // The page is served over TLS; a tracker loaded over plain http would be blocked as
            // mixed content, and the beacon would be dropped with it.
            for key in ["base_url", "collect_url"] {
                let value = read(key);
                if !value.is_empty() && !value.starts_with("https://") {
                    return Err(ApiError::validation(format!(
                        "{key} must use https in production"
                    ))
                    .with_field(key));
                }
            }
        }
        return Ok(());
    }

    let mut required: Vec<String> = ["base_url", "api_key", "webhook_secret"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    if service == "n8n" {
        required.extend(N8N_WEBHOOKS.iter().map(|name| format!("webhook_{name}")));
    }
    let missing: Vec<String> = required
        .into_iter()
        .filter(|key| read(key).is_empty())
        .collect();
    if !missing.is_empty() {
        return Err(ApiError::validation(format!(
            "{service} integration is missing required settings: {}",
            missing.join(", ")
        ))
        .with_field(missing[0].clone()));
    }

    if is_production {
        // A plain-http callback is dropped by the provider, and a plain-http webhook leaks its
        // signature material; both are refused where they are entered.
        let mut urls: Vec<String> = vec!["base_url".to_owned()];
        if service == "n8n" {
            urls.extend(N8N_WEBHOOKS.iter().map(|name| format!("webhook_{name}")));
        }
        if service == "nowpayments" {
            urls.push("ipn_callback_url".to_owned());
        }
        if service == "umami" {
            urls.push("collect_url".to_owned());
        }
        for key in urls {
            let value = read(&key);
            if !value.is_empty() && !value.starts_with("https://") {
                return Err(
                    ApiError::validation(format!("{key} must use https in production"))
                        .with_field(key),
                );
            }
        }
    }
    Ok(())
}

/// Persist the changed keys of one service and audit the change.
///
/// `proposed` holds the merged state; only keys whose value differs from `current` are written,
/// so an unchanged save writes no row and no audit entry.
pub async fn persist(
    pool: &MySqlPool,
    config: &Config,
    service: &str,
    current: &HashMap<String, String>,
    proposed: &HashMap<String, String>,
    actor_id: i64,
) -> Result<(), ApiError> {
    let mut changed: Vec<&String> = proposed
        .iter()
        .filter(|(key, value)| current.get(*key) != Some(*value))
        .map(|(key, _)| key)
        .collect();
    changed.sort();
    if changed.is_empty() {
        return Ok(());
    }

    for key in &changed {
        let value = &proposed[*key];
        let secret = SECRET_KEYS.contains(&key.as_str());
        let stored = if secret {
            encrypt_secret(value, &config.encryption_key).map_err(ApiError::internal)?
        } else {
            value.clone()
        };
        settings_repo::upsert_setting(pool, service, key, &stored, secret, actor_id)
            .await
            .map_err(ApiError::internal)?;
    }

    audit_repo::create(
        pool,
        actor_id,
        "integration_settings_update",
        "integration_settings",
        0,
        &serde_json::json!({ "service": service, "fields": changed }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(())
}

/// Build the wire shape for one service from its merged values.
pub fn response(
    service: &str,
    values: &HashMap<String, String>,
) -> crate::dto::integrations::IntegrationDto {
    use crate::dto::integrations::{IntegrationDto, SecretDto};

    let read = |key: &str| values.get(key).cloned().unwrap_or_default();
    let text = |key: &str| {
        let value = read(key);
        if value.trim().is_empty() {
            None
        } else {
            Some(value)
        }
    };
    let number = |key: &str| read(key).trim().parse::<i64>().ok();

    let webhook_urls = if service == "n8n" {
        N8N_WEBHOOKS
            .iter()
            .map(|name| (format!("webhook_{name}"), read(&format!("webhook_{name}"))))
            .collect()
    } else {
        HashMap::new()
    };

    let is_n8n = service == "n8n";
    let is_nowpayments = service == "nowpayments";
    let is_smtp = service == "smtp";
    let is_umami = service == "umami";

    IntegrationDto {
        service: service.to_owned(),
        enabled: read("enabled").eq_ignore_ascii_case("true"),
        base_url: text("base_url"),
        ipn_callback_url: text("ipn_callback_url"),
        api_key: if is_smtp {
            SecretDto::absent()
        } else {
            SecretDto::from_value(&read("api_key"))
        },
        webhook_secret: if is_smtp {
            SecretDto::absent()
        } else {
            SecretDto::from_value(&read("webhook_secret"))
        },
        password: if is_smtp {
            SecretDto::from_value(&read("password"))
        } else {
            SecretDto::absent()
        },
        webhook_urls,
        delivery_max_attempts: if is_n8n {
            number("delivery_max_attempts")
        } else {
            None
        },
        delivery_batch_size: if is_n8n {
            number("delivery_batch_size")
        } else {
            None
        },
        delivery_timeout_seconds: if is_n8n {
            number("delivery_timeout_seconds")
        } else {
            None
        },
        request_timeout_seconds: if is_nowpayments {
            number("request_timeout_seconds")
        } else {
            None
        },
        host: if is_smtp { text("host") } else { None },
        port: if is_smtp { number("port") } else { None },
        username: if is_smtp { text("username") } else { None },
        from_email: if is_smtp { text("from_email") } else { None },
        website_id: if is_umami { text("website_id") } else { None },
        collect_url: if is_umami { text("collect_url") } else { None },
    }
}

/// The Umami website id, as the tracker receives it.
///
/// It is not a secret — it ships inside every page — but it is still user input that ends up in an
/// HTML attribute, so it goes through the sanitizer like any other free-text field. An empty value
/// is allowed: that is how an operator clears it before switching the integration off.
fn website_id(value: &str) -> Result<String, ApiError> {
    let cleaned = crate::service::validation::sanitize_line(value)
        .map_err(|message| ApiError::validation(message).with_field("website_id"))?;
    if cleaned.chars().count() > 64 {
        return Err(ApiError::validation(
            "website_id must be a single token of at most 64 characters",
        )
        .with_field("website_id"));
    }
    Ok(cleaned)
}

/// A URL value: `http(s)`, no embedded credentials, and no trailing slash.
///
/// The trailing slash matters: n8n appends `/api/v1/...` and NOWPayments `/v1/...`, so a saved
/// `https://host/` produced `https://host//api/v1/...` — a 404 that looks like a wrong key.
fn url(value: &str, key: &str) -> Result<String, ApiError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let lowered = trimmed.to_ascii_lowercase();
    if !lowered.starts_with("http://") && !lowered.starts_with("https://") {
        return Err(ApiError::validation(format!("{key} must be a valid URL")).with_field(key));
    }
    let rest = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or("");
    let authority = rest.split('/').next().unwrap_or("");
    if authority.contains('@') {
        return Err(
            ApiError::validation("Integration URLs must not contain embedded credentials")
                .with_field(key),
        );
    }
    Ok(trimmed.trim_end_matches('/').to_owned())
}

/// `PUT /admin/integrations/{service}` — validate, persist and audit one configuration.
pub async fn save(
    pool: &MySqlPool,
    config: &Config,
    service: &str,
    body: &crate::dto::integrations::IntegrationUpdate,
    actor_id: i64,
) -> Result<crate::dto::integrations::IntegrationDto, ApiError> {
    if !is_known(service) {
        return Err(ApiError::not_found("Integration"));
    }
    let current = values(pool, config, service).await?;
    let mut proposed = current.clone();

    // `enabled` is a lowercase word, never `"True"`: `bool` is not a string, and the generic
    // stringify branch that used to run here stored the Python repr (B-86).
    proposed.insert(
        "enabled".to_owned(),
        if body.enabled { "true" } else { "false" }.to_owned(),
    );

    let mut set = |key: &str, value: &str| {
        proposed.insert(key.to_owned(), value.to_owned());
    };

    if let Some(value) = &body.base_url {
        set("base_url", &url(value, "base_url")?);
    }
    if let Some(value) = &body.ipn_callback_url {
        // An empty string is the documented way to clear it; a strict URL field would make a
        // saved callback permanent.
        set("ipn_callback_url", &url(value, "ipn_callback_url")?);
    }
    if service == "umami" {
        if let Some(value) = &body.website_id {
            set("website_id", &website_id(value)?);
        }
        if let Some(value) = &body.collect_url {
            // Empty keeps the provider's own default, exactly like the IPN callback.
            set("collect_url", &url(value, "collect_url")?);
        }
    }
    for (key, value) in [
        ("api_key", &body.api_key),
        ("webhook_secret", &body.webhook_secret),
        ("password", &body.password),
    ] {
        if let Some(value) = value {
            // A secret is write-only: blank keeps the saved one.
            if !value.trim().is_empty() {
                set(key, value.trim());
            }
        }
    }
    if let Some(urls) = &body.webhook_urls {
        for name in N8N_WEBHOOKS {
            if let Some(value) = urls.get(name) {
                set(
                    &format!("webhook_{name}"),
                    &url(value, &format!("webhook_{name}"))?,
                );
            }
        }
    }
    for (key, value) in [
        ("delivery_max_attempts", body.delivery_max_attempts),
        ("delivery_batch_size", body.delivery_batch_size),
        ("delivery_timeout_seconds", body.delivery_timeout_seconds),
        ("request_timeout_seconds", body.request_timeout_seconds),
        ("port", body.port),
    ] {
        if let Some(value) = value {
            set(key, &value.to_string());
        }
    }
    for (key, value) in [
        ("host", &body.host),
        ("username", &body.username),
        ("from_email", &body.from_email),
    ] {
        if let Some(value) = value {
            set(key, value.trim());
        }
    }

    validate(service, &proposed, config.is_production(), true)?;
    persist(pool, config, service, &current, &proposed, actor_id).await?;
    Ok(response(service, &proposed))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::validate;

    /// A complete SMTP configuration, as the panel would send it.
    fn smtp() -> HashMap<String, String> {
        let mut values = HashMap::new();
        for (key, value) in [
            ("enabled", "true"),
            ("host", "smtp.example.invalid"),
            ("port", "587"),
            ("username", ""),
            ("password", ""),
            ("from_email", "noreply@example.invalid"),
        ] {
            values.insert(key.to_owned(), value.to_owned());
        }
        values
    }

    #[test]
    fn a_disabled_service_needs_nothing() {
        let mut values = smtp();
        values.insert("enabled".to_owned(), "false".to_owned());
        values.insert("from_email".to_owned(), String::new());
        values.insert("port".to_owned(), "0".to_owned());
        assert!(validate("smtp", &values, true, true).is_ok());
    }

    #[test]
    fn enabled_smtp_requires_a_sender_address() {
        let mut values = smtp();
        values.insert("from_email".to_owned(), String::new());
        let error = validate("smtp", &values, true, true).expect_err("must be refused");
        assert_eq!(error.field.as_deref(), Some("from_email"));
    }

    #[test]
    fn enabled_smtp_requires_a_parseable_sender() {
        let mut values = smtp();
        values.insert("from_email".to_owned(), "not-an-address".to_owned());
        let error = validate("smtp", &values, true, true).expect_err("must be refused");
        assert_eq!(error.field.as_deref(), Some("from_email"));
    }

    #[test]
    fn enabled_smtp_requires_a_port_in_range() {
        for port in ["0", "70000", "", "smtp"] {
            let mut values = smtp();
            values.insert("port".to_owned(), port.to_owned());
            match validate("smtp", &values, true, true) {
                Ok(()) => panic!("port {port:?} must be refused"),
                Err(error) => assert_eq!(error.field.as_deref(), Some("port"), "port {port:?}"),
            }
        }
    }

    #[test]
    fn a_complete_smtp_passes() {
        assert!(validate("smtp", &smtp(), true, true).is_ok());
    }
}
