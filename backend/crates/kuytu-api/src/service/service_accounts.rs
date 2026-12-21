//! Service-account credentials minted outside the API (`kuytu-admin`).
//!
//! The API can list and revoke keys, but it deliberately cannot *create* one: a machine
//! credential must be minted by an operator with database access, and the plaintext must never
//! travel through HTTP. The Python CLI owned this; the cutover moves it here so deleting
//! `backend/` does not delete the only way to create an n8n key (ADR-069).
//!
//! A key is `svc_<8 hex>_<43 chars>`. The prefix is public and indexed; only `sha256(secret)` is
//! stored. The plaintext is printed once and never logged.
//!
//! Every command runs in one transaction: an account without its key (or a key without its audit
//! row) would be a half-created credential.

use chrono::NaiveDateTime;
use kuytu_core::crypto;
use sqlx::MySqlPool;

use crate::repo::audit as audit_repo;
use crate::repo::service_account as repo;

/// The five powers an automation may hold. There is deliberately no scope for sanctions, role
/// changes, money or platform administration.
pub const SCOPES: [&str; 5] = [
    "moderation:read",
    "moderation:review",
    "moderation:decide",
    "reports:triage",
    "stories:generate",
];

/// A freshly minted key, with the plaintext the caller prints exactly once.
#[derive(Debug)]
pub struct MintedKey {
    pub account_id: i64,
    pub name: String,
    pub scopes: Vec<String>,
    pub prefix: String,
    pub secret: String,
    pub label: Option<String>,
    pub expires_at: Option<NaiveDateTime>,
    pub created: bool,
}

/// Parse and validate `--scopes a,b`: unknown names are refused, duplicates dropped, order kept.
pub fn validate_scopes(raw: &str) -> Result<Vec<String>, String> {
    let mut cleaned: Vec<String> = Vec::new();
    for scope in raw
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        if !SCOPES.contains(&scope) {
            return Err(format!(
                "unknown scope: {scope}. Allowed: {}",
                SCOPES.join(", ")
            ));
        }
        if !cleaned.iter().any(|existing| existing == scope) {
            cleaned.push(scope.to_owned());
        }
    }
    if cleaned.is_empty() {
        return Err("at least one scope is required".to_owned());
    }
    Ok(cleaned)
}

/// Mint a key inside `tx`: `(prefix, plaintext, expires_at)`.
async fn mint(
    conn: &mut sqlx::MySqlConnection,
    account_id: i64,
    label: Option<&str>,
    expires_in_days: Option<i64>,
) -> Result<(String, String, Option<NaiveDateTime>), String> {
    let prefix = format!(
        "svc_{}",
        crypto::generate_token(4).map_err(|error| error.to_string())?
    );
    let secret_part = crypto::generate_url_safe_secret(32).map_err(|error| error.to_string())?;
    let secret = format!("{prefix}_{secret_part}");
    let expires_at = expires_in_days
        .filter(|days| *days > 0)
        .map(|days| chrono::Utc::now().naive_utc() + chrono::Duration::days(days));
    repo::insert_key(
        conn,
        account_id,
        &prefix,
        &crypto::sha256_hex(&secret_part),
        label,
        expires_at,
    )
    .await
    .map_err(|error| error.to_string())?;
    Ok((prefix, secret, expires_at))
}

/// Create the account (idempotent by name) and mint a key.
pub async fn create(
    pool: &MySqlPool,
    name: &str,
    scopes_raw: &str,
    label: Option<&str>,
    expires_in_days: Option<i64>,
) -> Result<MintedKey, String> {
    let scopes = validate_scopes(scopes_raw)?;
    let name = name.trim();
    if name.is_empty() {
        return Err("the service account name is required".to_owned());
    }

    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    let (account, created) = repo::upsert_account(&mut tx, name, &scopes, None)
        .await
        .map_err(|error| error.to_string())?;
    let (prefix, secret, expires_at) = mint(&mut tx, account.id, label, expires_in_days).await?;
    audit_repo::create_actor_conn(
        &mut tx,
        None,
        None,
        "service_key_create",
        "service_account",
        account.id,
        &serde_json::json!({
            "actor": "system",
            "prefix": prefix,
            "label": label,
            "scopes": scopes,
        }),
    )
    .await
    .map_err(|error| error.to_string())?;
    tx.commit().await.map_err(|error| error.to_string())?;

    Ok(MintedKey {
        account_id: account.id,
        name: account.name,
        scopes,
        prefix,
        secret,
        label: label.map(str::to_owned),
        expires_at,
        created,
    })
}

/// Change an existing account's scopes without minting a key.
pub async fn update_scopes(
    pool: &MySqlPool,
    name: &str,
    scopes_raw: &str,
) -> Result<(String, Vec<String>), String> {
    let scopes = validate_scopes(scopes_raw)?;
    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    let (account, _) = repo::upsert_account(&mut tx, name.trim(), &scopes, None)
        .await
        .map_err(|error| error.to_string())?;
    audit_repo::create_actor_conn(
        &mut tx,
        None,
        None,
        "service_account_scopes_update",
        "service_account",
        account.id,
        &serde_json::json!({ "actor": "system", "scopes": scopes }),
    )
    .await
    .map_err(|error| error.to_string())?;
    tx.commit().await.map_err(|error| error.to_string())?;
    Ok((account.name, scopes))
}

/// Add a key to an existing account. The old keys keep working until revoked.
pub async fn rotate(
    pool: &MySqlPool,
    name: &str,
    label: Option<&str>,
) -> Result<MintedKey, String> {
    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    let account = repo::account_by_name(&mut tx, name.trim())
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("no service account named {}", name.trim()))?;
    let scopes: Vec<String> = serde_json::from_str(&account.scopes).unwrap_or_default();
    let (prefix, secret, expires_at) = mint(&mut tx, account.id, label, None).await?;
    audit_repo::create_actor_conn(
        &mut tx,
        None,
        None,
        "service_key_create",
        "service_account",
        account.id,
        &serde_json::json!({
            "actor": "system",
            "prefix": prefix,
            "label": label,
            "scopes": scopes,
            "rotation": true,
        }),
    )
    .await
    .map_err(|error| error.to_string())?;
    tx.commit().await.map_err(|error| error.to_string())?;

    Ok(MintedKey {
        account_id: account.id,
        name: account.name,
        scopes,
        prefix,
        secret,
        label: label.map(str::to_owned),
        expires_at,
        created: false,
    })
}

/// Revoke one key by its public prefix; `None` when no such key exists.
///
/// Answers `(prefix, revoked_at)`; the timestamp is the one already on the row when the key had
/// been revoked before, which is why the caller can print "already revoked".
pub async fn revoke(
    pool: &MySqlPool,
    prefix: &str,
) -> Result<Option<(String, Option<String>)>, String> {
    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    let account_id: Option<i64> =
        sqlx::query_scalar("SELECT service_account_id FROM service_keys WHERE key_prefix = ?")
            .bind(prefix)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
    let Some(account_id) = account_id else {
        return Ok(None);
    };

    let revoked = repo::revoke_by_prefix_conn(&mut tx, prefix)
        .await
        .map_err(|error| error.to_string())?;
    audit_repo::create_actor_conn(
        &mut tx,
        None,
        Some(account_id),
        "service_key_revoke",
        "service_account",
        account_id,
        &serde_json::json!({ "actor": "system", "prefix": prefix }),
    )
    .await
    .map_err(|error| error.to_string())?;
    tx.commit().await.map_err(|error| error.to_string())?;

    Ok(Some((
        prefix.to_owned(),
        revoked.map(|stamp| stamp.format("%Y-%m-%dT%H:%M:%S%.6f").to_string()),
    )))
}

/// Every account with its keys — prefixes and timestamps only, never a secret.
pub async fn list(pool: &MySqlPool) -> Result<Vec<repo::AccountWithKeys>, String> {
    repo::accounts_with_keys(pool, 0, 1000)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_are_validated_deduplicated_and_ordered() {
        assert_eq!(
            validate_scopes("moderation:read, moderation:review,moderation:read").unwrap(),
            vec!["moderation:read", "moderation:review"]
        );
        assert!(validate_scopes("money:withdraw").is_err());
        assert!(validate_scopes("").is_err());
    }
}
