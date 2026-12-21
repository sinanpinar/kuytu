//! Bootstrap configuration.
//!
//! Mirrors `backend/app/core/config.py` field for field, from the same environment variables
//! and the same single repository-root `.env` file. Only values that must exist **before** the
//! database is reachable live here: infrastructure, deployment topology, bootstrap secrets and
//! the singletons the process cannot start without.
//!
//! Two rules are inherited from the Python application on purpose:
//!
//! * a process-environment value wins over the `.env` file (pydantic-settings behaviour);
//! * a missing required value stops the process instead of silently connecting somewhere
//!   unintended.

use std::collections::HashMap;
use std::path::PathBuf;

use thiserror::Error;

/// Everything the process needs before it can serve a single request.
#[derive(Debug, Clone)]
pub struct Config {
    // ── App ──────────────────────────────────────────────────────────
    pub app_env: String,
    pub debug: bool,
    pub log_level: String,
    pub log_format: String,
    pub secret_key: String,
    pub cors_origins: String,
    pub trusted_hosts: String,
    pub site_url: String,
    pub api_host: String,
    pub api_port: u16,

    // ── Database ─────────────────────────────────────────────────────
    pub db_host: String,
    pub db_port: u16,
    pub db_name: String,
    pub db_user: String,
    pub db_password: String,
    pub db_max_connections: u32,
    /// MySQL TLS mode. Defaults to `disabled`, which is what the Python/PyMySQL stack did;
    /// a managed database sets `required` or `verify_identity`.
    pub db_ssl_mode: String,

    // ── Redis ────────────────────────────────────────────────────────
    pub redis_host: String,
    pub redis_port: u16,
    pub redis_password: String,
    pub redis_db: i64,

    // ── Cache ────────────────────────────────────────────────────────
    pub cache_enabled: bool,
    pub cache_ttl_seconds: u64,

    // ── Schema ───────────────────────────────────────────────────────
    /// Whether this process applies `backend/migrations/` on boot (`RUN_MIGRATIONS`).
    ///
    /// The Python entrypoint owned this step; the Rust API keeps it so `docker compose up` stays a
    /// one-command bootstrap and `RUN_MIGRATIONS=0` still means "a dedicated job owns the schema"
    /// (ADR-069).
    pub run_migrations: bool,

    // ── JWT / security ───────────────────────────────────────────────
    pub jwt_secret: String,
    pub jwt_algorithm: String,
    /// Raw value as configured; [`Config::encryption_key`] holds the decoded bytes.
    pub settings_encryption_key: String,
    /// AES-256-GCM key decoded from `SETTINGS_ENCRYPTION_KEY` (32 bytes).
    pub encryption_key: [u8; 32],

    // ── Request handling / hardening ─────────────────────────────────
    pub trust_proxy_headers: bool,
    pub auth_echo_codes: bool,
    /// HMAC key the mock/legacy webhook endpoint verifies against (`WEBHOOK_SECRET`).
    pub webhook_secret: String,
    /// Whether the mock payment provider is advertised (development only, `MOCK_PAYMENTS_ENABLED`).
    pub mock_payments_enabled: bool,
    pub security_headers_enabled: bool,
    pub hsts_enabled: bool,
    pub hsts_max_age_seconds: u64,
    /// How often the worker moves the Redis-buffered ad counters into `ad_campaigns`
    /// (`AD_BUFFER_FLUSH_INTERVAL_SECONDS`). The worker clamps it to at least 15 s.
    pub ad_flush_interval_seconds: u32,
    /// Whether `GET /openapi.json` answers. There is **no** interactive documentation surface: the
    /// Swagger and ReDoc pages were never ported at the cutover, so `DOCS_ENABLED` was removed
    /// rather than kept as a switch that changes nothing (ADR-080).
    pub openapi_json_enabled: bool,
}

/// Why the configuration could not be loaded. Every variant names the offending variable, so a
/// failed boot says what to fix instead of "invalid configuration".
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable(s): {}", .0.join(", "))]
    Missing(Vec<String>),
    #[error("{0} must be an integer, got {1:?}")]
    NotAnInteger(&'static str, String),
    #[error("{0} must be a boolean (true/false/1/0/yes/no/on/off), got {1:?}")]
    NotABool(&'static str, String),
    #[error("JWT_ALGORITHM must be HS256; this build implements HS256 only (got {0:?})")]
    UnsupportedJwtAlgorithm(String),
    #[error("SETTINGS_ENCRYPTION_KEY is required: generate a 32-byte URL-safe base64 key")]
    MissingEncryptionKey,
    #[error("SETTINGS_ENCRYPTION_KEY must be URL-safe base64 decoding to exactly 32 bytes")]
    InvalidEncryptionKey,
}

impl Config {
    /// Load the configuration from the process environment, reading the `.env` file first.
    ///
    /// `ENV_FILE` selects a different file (the Python application reads it the same way). A
    /// missing file is not an error: a container receives its values as real environment
    /// variables.
    pub fn from_env() -> Result<Self, ConfigError> {
        load_dotenv();
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Build a configuration from an arbitrary lookup, so the parser is unit-testable without
    /// touching the process environment.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let required = [
            "SECRET_KEY",
            "CORS_ORIGINS",
            "TRUSTED_HOSTS",
            "SITE_URL",
            "API_HOST",
            "API_PORT",
            "DB_HOST",
            "DB_PORT",
            "DB_NAME",
            "DB_USER",
            "DB_PASSWORD",
            "REDIS_HOST",
            "REDIS_PORT",
            "REDIS_DB",
            "JWT_SECRET",
        ];
        let mut missing: Vec<String> = Vec::new();
        for key in required {
            let present = lookup(key).is_some_and(|value| !value.trim().is_empty());
            if !present {
                missing.push(key.to_owned());
            }
        }
        if !missing.is_empty() {
            return Err(ConfigError::Missing(missing));
        }

        let get = |key: &str| lookup(key).unwrap_or_default();

        let settings_encryption_key = get("SETTINGS_ENCRYPTION_KEY");
        if settings_encryption_key.trim().is_empty() {
            return Err(ConfigError::MissingEncryptionKey);
        }
        let encryption_key = decode_encryption_key(&settings_encryption_key)
            .ok_or(ConfigError::InvalidEncryptionKey)?;

        let jwt_algorithm = value_or(&get("JWT_ALGORITHM"), "HS256");
        if !jwt_algorithm.eq_ignore_ascii_case("HS256") {
            return Err(ConfigError::UnsupportedJwtAlgorithm(jwt_algorithm));
        }

        Ok(Self {
            app_env: value_or(&get("APP_ENV"), "development"),
            debug: parse_bool("DEBUG", &value_or(&get("DEBUG"), "true"))?,
            log_level: value_or(&get("LOG_LEVEL"), "DEBUG"),
            log_format: value_or(&get("LOG_FORMAT"), "json"),
            secret_key: get("SECRET_KEY"),
            cors_origins: get("CORS_ORIGINS"),
            trusted_hosts: get("TRUSTED_HOSTS"),
            site_url: get("SITE_URL"),
            api_host: get("API_HOST"),
            api_port: parse_int("API_PORT", &get("API_PORT"))?,

            db_host: get("DB_HOST"),
            db_port: parse_int("DB_PORT", &get("DB_PORT"))?,
            db_name: get("DB_NAME"),
            db_user: get("DB_USER"),
            db_password: get("DB_PASSWORD"),
            db_max_connections: parse_int(
                "DB_MAX_CONNECTIONS",
                &value_or(&get("DB_MAX_CONNECTIONS"), "10"),
            )?,
            db_ssl_mode: value_or(&get("DB_SSL_MODE"), "disabled").to_ascii_lowercase(),

            redis_host: get("REDIS_HOST"),
            redis_port: parse_int("REDIS_PORT", &get("REDIS_PORT"))?,
            redis_password: get("REDIS_PASSWORD"),
            redis_db: parse_int("REDIS_DB", &get("REDIS_DB"))?,

            cache_enabled: parse_bool("CACHE_ENABLED", &value_or(&get("CACHE_ENABLED"), "true"))?,
            cache_ttl_seconds: parse_int(
                "CACHE_TTL_SECONDS",
                &value_or(&get("CACHE_TTL_SECONDS"), "60"),
            )?,

            run_migrations: parse_bool("RUN_MIGRATIONS", &value_or(&get("RUN_MIGRATIONS"), "1"))?,

            jwt_secret: get("JWT_SECRET"),
            jwt_algorithm,
            settings_encryption_key,
            encryption_key,

            trust_proxy_headers: parse_bool(
                "TRUST_PROXY_HEADERS",
                &value_or(&get("TRUST_PROXY_HEADERS"), "false"),
            )?,
            auth_echo_codes: parse_bool(
                "AUTH_ECHO_CODES",
                &value_or(&get("AUTH_ECHO_CODES"), "false"),
            )?,
            webhook_secret: value_or(&get("WEBHOOK_SECRET"), ""),
            mock_payments_enabled: parse_bool(
                "MOCK_PAYMENTS_ENABLED",
                &value_or(&get("MOCK_PAYMENTS_ENABLED"), "true"),
            )?,
            security_headers_enabled: parse_bool(
                "SECURITY_HEADERS_ENABLED",
                &value_or(&get("SECURITY_HEADERS_ENABLED"), "true"),
            )?,
            hsts_enabled: parse_bool("HSTS_ENABLED", &value_or(&get("HSTS_ENABLED"), "false"))?,
            hsts_max_age_seconds: parse_int(
                "HSTS_MAX_AGE_SECONDS",
                &value_or(&get("HSTS_MAX_AGE_SECONDS"), "31536000"),
            )?,
            ad_flush_interval_seconds: parse_int(
                "AD_BUFFER_FLUSH_INTERVAL_SECONDS",
                &value_or(&get("AD_BUFFER_FLUSH_INTERVAL_SECONDS"), "300"),
            )?,
            openapi_json_enabled: parse_bool(
                "OPENAPI_JSON_ENABLED",
                &value_or(&get("OPENAPI_JSON_ENABLED"), "true"),
            )?,
        })
    }

    /// True when the process runs a real deployment (drives HSTS and the startup gates).
    pub fn is_production(&self) -> bool {
        self.app_env.eq_ignore_ascii_case("production")
    }

    /// `CORS_ORIGINS` split into individual origins, empty entries dropped.
    pub fn cors_origins_list(&self) -> Vec<String> {
        split_list(&self.cors_origins)
    }

    /// `TRUSTED_HOSTS` split into individual host patterns, empty entries dropped.
    pub fn trusted_hosts_list(&self) -> Vec<String> {
        split_list(&self.trusted_hosts)
    }

    /// `redis://` URL built from the discrete settings.
    ///
    /// The password is percent-encoded: a Redis password is free-form and may contain `@`, `/`
    /// or `:`, each of which would otherwise change how the URL is parsed.
    pub fn redis_url(&self) -> String {
        if self.redis_password.is_empty() {
            format!(
                "redis://{}:{}/{}",
                self.redis_host, self.redis_port, self.redis_db
            )
        } else {
            format!(
                "redis://:{}@{}:{}/{}",
                percent_encode(&self.redis_password),
                self.redis_host,
                self.redis_port,
                self.redis_db
            )
        }
    }
}

/// Read the repository `.env` (or `ENV_FILE`), without overriding real environment variables.
fn load_dotenv() {
    let file = std::env::var("ENV_FILE").unwrap_or_else(|_| ".env".to_owned());
    let path = dotenv_path_from(&file);
    // A missing file is normal in a container; the application still boots because every value
    // may come from the real environment instead.
    if path.exists() {
        let _ = dotenvy::from_filename(&path);
    }
}

/// The `.env` path the process would read, for diagnostics and tests.
pub fn dotenv_path_from(file: &str) -> PathBuf {
    PathBuf::from(file)
}

fn value_or(value: &str, default: &str) -> String {
    if value.trim().is_empty() {
        default.to_owned()
    } else {
        value.to_owned()
    }
}

fn split_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn parse_bool(name: &'static str, raw: &str) -> Result<bool, ConfigError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        _ => Err(ConfigError::NotABool(name, raw.to_owned())),
    }
}

fn parse_int<T>(name: &'static str, raw: &str) -> Result<T, ConfigError>
where
    T: std::str::FromStr,
{
    raw.trim()
        .parse::<T>()
        .map_err(|_| ConfigError::NotAnInteger(name, raw.to_owned()))
}

/// Decode `SETTINGS_ENCRYPTION_KEY` (URL-safe base64) and require exactly 32 bytes.
fn decode_encryption_key(encoded: &str) -> Option<[u8; 32]> {
    use base64::Engine as _;
    use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};

    let trimmed = encoded.trim();
    // Both forms occur in the wild: the Python generator emits padding, a copy/paste may lose
    // it (`urlsafe_b64decode` fixes the padding up before decoding).
    let decoded = URL_SAFE
        .decode(trimmed)
        .or_else(|_| URL_SAFE_NO_PAD.decode(trimmed))
        .ok()?;
    decoded.as_slice().try_into().ok()
}

/// Percent-encode everything outside the RFC 3986 unreserved set, so a password cannot change
/// the shape of the URL it is embedded in.
fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(*byte as char);
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}

/// Test-only helper: a configuration whose values parse, built from a map.
pub fn config_from_map(map: HashMap<String, String>) -> Result<Config, ConfigError> {
    Config::from_lookup(|key| map.get(key).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE;

    fn base_map() -> HashMap<String, String> {
        let key = URL_SAFE.encode([7u8; 32]);
        [
            ("SECRET_KEY", "s"),
            ("CORS_ORIGINS", "https://a.example, https://b.example"),
            ("TRUSTED_HOSTS", "localhost, api.example"),
            ("SITE_URL", "https://example"),
            ("API_HOST", "0.0.0.0"),
            ("API_PORT", "8000"),
            ("DB_HOST", "mysql"),
            ("DB_PORT", "3306"),
            ("DB_NAME", "db"),
            ("DB_USER", "u"),
            ("DB_PASSWORD", "p"),
            ("REDIS_HOST", "redis"),
            ("REDIS_PORT", "6379"),
            ("REDIS_DB", "0"),
            ("JWT_SECRET", "j"),
            ("SETTINGS_ENCRYPTION_KEY", key.as_str()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
    }

    #[test]
    fn parses_a_complete_environment() {
        let config = config_from_map(base_map()).expect("config parses");
        assert_eq!(config.api_port, 8000);
        assert_eq!(config.db_port, 3306);
        assert_eq!(config.redis_db, 0);
        assert!(config.cache_enabled);
        assert!(!config.is_production());
        assert_eq!(
            config.cors_origins_list(),
            vec!["https://a.example", "https://b.example"]
        );
        assert_eq!(
            config.trusted_hosts_list(),
            vec!["localhost", "api.example"]
        );
    }

    #[test]
    fn missing_variables_are_all_reported_at_once() {
        let mut map = base_map();
        map.remove("DB_HOST");
        map.remove("JWT_SECRET");
        match config_from_map(map) {
            Err(ConfigError::Missing(missing)) => {
                assert_eq!(missing, vec!["DB_HOST".to_owned(), "JWT_SECRET".to_owned()]);
            }
            other => panic!("expected Missing, got {other:?}"),
        }
    }

    #[test]
    fn an_empty_encryption_key_is_refused() {
        let mut map = base_map();
        map.insert("SETTINGS_ENCRYPTION_KEY".to_owned(), String::new());
        assert!(matches!(
            config_from_map(map),
            Err(ConfigError::MissingEncryptionKey)
        ));
    }

    #[test]
    fn a_short_encryption_key_is_refused() {
        let mut map = base_map();
        map.insert(
            "SETTINGS_ENCRYPTION_KEY".to_owned(),
            URL_SAFE.encode([1u8; 16]),
        );
        assert!(matches!(
            config_from_map(map),
            Err(ConfigError::InvalidEncryptionKey)
        ));
    }

    #[test]
    fn only_hs256_is_accepted() {
        let mut map = base_map();
        map.insert("JWT_ALGORITHM".to_owned(), "RS256".to_owned());
        assert!(matches!(
            config_from_map(map),
            Err(ConfigError::UnsupportedJwtAlgorithm(_))
        ));
    }

    #[test]
    fn an_unknown_database_tls_mode_fails_at_connect_time_not_silently() {
        // The mode is validated where the pool is built (db.rs), so a typo cannot silently
        // downgrade the connection; the configuration keeps the raw value.
        let mut map = base_map();
        map.insert("DB_SSL_MODE".to_owned(), "REQUIRED".to_owned());
        let config = config_from_map(map).expect("config parses");
        assert_eq!(config.db_ssl_mode, "required");
    }

    #[test]
    fn a_redis_password_cannot_change_the_url_shape() {
        let mut map = base_map();
        map.insert("REDIS_PASSWORD".to_owned(), "p@ss/word:s".to_owned());
        let config = config_from_map(map).expect("config parses");
        assert_eq!(
            config.redis_url(),
            "redis://:p%40ss%2Fword%3As@redis:6379/0"
        );
    }

    #[test]
    fn an_empty_redis_password_produces_no_userinfo() {
        let config = config_from_map(base_map()).expect("config parses");
        assert_eq!(config.redis_url(), "redis://redis:6379/0");
    }
}
