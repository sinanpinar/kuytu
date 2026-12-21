//! MySQL access: one pool for the process, built from the discrete configuration fields.
//!
//! The options are assembled field by field instead of from a DSN string, so a password
//! containing `@`, `/` or `:` cannot be mis-parsed as part of the connection URL.

use std::time::Duration;

use sqlx::MySqlPool;
use sqlx::mysql::{MySqlConnectOptions, MySqlPoolOptions, MySqlSslMode};

use crate::config::Config;

/// Map `DB_SSL_MODE` onto sqlx's TLS policy.
///
/// An unknown word is an error, not a silent downgrade: a typo in a production deployment must
/// not turn an encrypted connection into a plaintext one.
pub fn parse_ssl_mode(raw: &str) -> Result<MySqlSslMode, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "disabled" | "disable" | "off" => Ok(MySqlSslMode::Disabled),
        "preferred" | "prefer" => Ok(MySqlSslMode::Preferred),
        "required" | "require" => Ok(MySqlSslMode::Required),
        "verify_ca" | "verify-ca" => Ok(MySqlSslMode::VerifyCa),
        "verify_identity" | "verify-identity" => Ok(MySqlSslMode::VerifyIdentity),
        other => Err(format!(
            "DB_SSL_MODE must be one of disabled|preferred|required|verify_ca|verify_identity, got {other:?}"
        )),
    }
}

/// Build the connection options from the discrete configuration fields.
fn options(config: &Config) -> anyhow::Result<MySqlConnectOptions> {
    let ssl_mode =
        parse_ssl_mode(&config.db_ssl_mode).map_err(|message| anyhow::anyhow!("{message}"))?;

    Ok(MySqlConnectOptions::new()
        .host(&config.db_host)
        .port(config.db_port)
        .username(&config.db_user)
        .password(&config.db_password)
        .database(&config.db_name)
        .ssl_mode(ssl_mode))
}

/// Connect the process-wide pool eagerly, failing when MySQL is unreachable.
///
/// Used by binaries that must not start without a database (`cli`, tests); the API prefers
/// [`connect_lazy`].
pub async fn connect(config: &Config) -> anyhow::Result<MySqlPool> {
    let pool = MySqlPoolOptions::new()
        .max_connections(config.db_max_connections)
        .min_connections(0)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options(config)?)
        .await?;

    Ok(pool)
}

/// Build the pool without dialling: the first checkout opens a connection.
///
/// A database that is down at boot then shows up as `/ready` answering `503` instead of a
/// crash-looping process — the behaviour SQLAlchemy's lazy engine gave the Python application.
pub fn connect_lazy(config: &Config) -> anyhow::Result<MySqlPool> {
    Ok(MySqlPoolOptions::new()
        .max_connections(config.db_max_connections)
        .min_connections(0)
        .acquire_timeout(Duration::from_secs(10))
        .connect_lazy_with(options(config)?))
}

/// Readiness probe: a single `SELECT 1` proves the pool can reach MySQL.
pub async fn ping(pool: &MySqlPool) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT 1").execute(pool).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_documented_mode_maps() {
        // `MySqlSslMode` does not implement `PartialEq`, so the mapping is asserted by variant.
        assert!(matches!(
            parse_ssl_mode("disabled"),
            Ok(MySqlSslMode::Disabled)
        ));
        assert!(matches!(
            parse_ssl_mode("PREFERRED"),
            Ok(MySqlSslMode::Preferred)
        ));
        assert!(matches!(
            parse_ssl_mode(" required "),
            Ok(MySqlSslMode::Required)
        ));
        assert!(matches!(
            parse_ssl_mode("verify-ca"),
            Ok(MySqlSslMode::VerifyCa)
        ));
        assert!(matches!(
            parse_ssl_mode("verify_identity"),
            Ok(MySqlSslMode::VerifyIdentity)
        ));
    }

    #[test]
    fn an_unknown_mode_is_an_error() {
        assert!(parse_ssl_mode("sometimes").is_err());
    }
}
