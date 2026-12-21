//! The `settings` table, platform rows only (`service = 'app'`).

use std::collections::HashMap;

use sqlx::MySqlPool;

/// Every platform setting as canonical strings.
///
/// Integration rows (`service = 'nowpayments' | 'n8n' | 'smtp'`) are deliberately excluded: they
/// hold encrypted secrets that this query has no business loading, and `service` is `NOT NULL`
/// precisely so the filter is exact (ADR-049).
pub async fn app_settings(pool: &MySqlPool) -> sqlx::Result<HashMap<String, String>> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT setting_key, value FROM settings WHERE service = 'app'")
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().collect())
}

/// Upsert one platform setting.
///
/// `(service, setting_key)` is unique, so `ON DUPLICATE KEY UPDATE` is the whole write; `service`
/// is always `'app'` here and `is_secret` is always false — an encrypted value is an integration's
/// business (ADR-049/ADR-056).
pub async fn upsert_app_setting(
    pool: &MySqlPool,
    key: &str,
    value: &str,
    actor_id: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO settings (service, setting_key, value, is_secret, updated_by, updated_at) \
         VALUES ('app', ?, ?, 0, ?, ?) \
         ON DUPLICATE KEY UPDATE value = VALUES(value), is_secret = 0, \
         updated_by = VALUES(updated_by), updated_at = VALUES(updated_at)",
    )
    .bind(key)
    .bind(value)
    .bind(actor_id)
    .bind(chrono::Utc::now().naive_utc())
    .execute(pool)
    .await
    .map(|_| ())
}

/// Remove one platform setting, which returns it to its documented default.
pub async fn delete_app_setting(pool: &MySqlPool, key: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM settings WHERE service = 'app' AND setting_key = ?")
        .bind(key)
        .execute(pool)
        .await
        .map(|_| ())
}

/// Upsert one setting of any service, with its secrecy flag.
///
/// The platform's own rows and an integration's rows share this table (ADR-049); the difference is
/// only the `service` value and whether the stored value is ciphertext.
pub async fn upsert_setting(
    pool: &MySqlPool,
    service: &str,
    key: &str,
    value: &str,
    is_secret: bool,
    actor_id: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO settings (service, setting_key, value, is_secret, updated_by, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE value = VALUES(value), is_secret = VALUES(is_secret), \
         updated_by = VALUES(updated_by), updated_at = VALUES(updated_at)",
    )
    .bind(service)
    .bind(key)
    .bind(value)
    .bind(is_secret)
    .bind(actor_id)
    .bind(chrono::Utc::now().naive_utc())
    .execute(pool)
    .await
    .map(|_| ())
}

/// Every row of one service, as `(key, value, is_secret)`.
///
/// Integration rows are read with this; the platform's own (`service = 'app'`) go through
/// [`app_settings`], which deliberately ignores the secrecy flag because nothing there is secret.
pub async fn service_rows(
    pool: &MySqlPool,
    service: &str,
) -> sqlx::Result<Vec<(String, String, bool)>> {
    sqlx::query_as("SELECT setting_key, value, is_secret FROM settings WHERE service = ?")
        .bind(service)
        .fetch_all(pool)
        .await
}

/// Whether an integration is switched on (`enabled` is stored as the lowercase word).
///
/// Reads the row directly instead of decrypting the whole integration: the outbox only needs to
/// know whether n8n is listening, and a disabled integration must not make a submission fail.
pub async fn integration_enabled(pool: &MySqlPool, service: &str) -> sqlx::Result<bool> {
    let value: Option<String> = sqlx::query_scalar(
        "SELECT value FROM settings WHERE service = ? AND setting_key = 'enabled'",
    )
    .bind(service)
    .fetch_optional(pool)
    .await?;
    Ok(value
        .map(|raw| raw.eq_ignore_ascii_case("true"))
        .unwrap_or(false))
}
