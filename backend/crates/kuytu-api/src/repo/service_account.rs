//! `service_accounts` / `service_keys`: the machine credentials the automation layer uses.
//!
//! A key is `svc_<prefix>_<secret>`; only `sha256(secret)` is stored, and the comparison happens
//! in the service. Nothing here returns a secret, and nothing logs one.

use sqlx::MySqlPool;

/// One account as authentication needs it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AccountRow {
    pub id: i64,
    pub name: String,
    pub scopes: String,
    pub is_active: bool,
}

/// A key plus the account it belongs to.
#[derive(Debug, Clone)]
pub struct KeyRow {
    pub id: i64,
    pub service_account_id: i64,
    pub key_prefix: String,
    pub key_hash: String,
    pub label: Option<String>,
    pub expires_at: Option<chrono::NaiveDateTime>,
    pub revoked_at: Option<chrono::NaiveDateTime>,
    pub last_used_at: Option<chrono::NaiveDateTime>,
    pub last_used_ip: Option<String>,
    pub created_at: chrono::NaiveDateTime,
}

/// One key of an account, as the operator view lists it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OperatorKeyRow {
    pub id: i64,
    pub service_account_id: i64,
    pub key_prefix: String,
    pub label: Option<String>,
    pub created_at: chrono::NaiveDateTime,
    pub last_used_at: Option<chrono::NaiveDateTime>,
    pub last_used_ip: Option<String>,
    pub expires_at: Option<chrono::NaiveDateTime>,
    pub revoked_at: Option<chrono::NaiveDateTime>,
}

/// One account with its keys, for `GET /admin/service-accounts`.
#[derive(Debug, Clone)]
pub struct AccountWithKeys {
    pub id: i64,
    pub name: String,
    pub scopes: Vec<String>,
    pub is_active: bool,
    pub created_at: chrono::NaiveDateTime,
    pub keys: Vec<OperatorKeyRow>,
}

/// Find a key by its public prefix, with its account.
pub async fn key_by_prefix(
    pool: &MySqlPool,
    prefix: &str,
) -> sqlx::Result<Option<(KeyRow, AccountRow)>> {
    let row = sqlx::query_as::<
        _,
        (
            i64,
            i64,
            String,
            String,
            Option<String>,
            Option<chrono::NaiveDateTime>,
            Option<chrono::NaiveDateTime>,
            Option<chrono::NaiveDateTime>,
            Option<String>,
            chrono::NaiveDateTime,
            i64,
            String,
            String,
            bool,
        ),
    >(
        "SELECT k.id, k.service_account_id, k.key_prefix, k.key_hash, k.label, k.expires_at, \
         k.revoked_at, k.last_used_at, k.last_used_ip, k.created_at, \
         a.id, a.name, CAST(a.scopes AS CHAR) AS scopes, a.is_active \
         FROM service_keys k JOIN service_accounts a ON a.id = k.service_account_id \
         WHERE k.key_prefix = ?",
    )
    .bind(prefix)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| {
        (
            KeyRow {
                id: row.0,
                service_account_id: row.1,
                key_prefix: row.2,
                key_hash: row.3,
                label: row.4,
                expires_at: row.5,
                revoked_at: row.6,
                last_used_at: row.7,
                last_used_ip: row.8,
                created_at: row.9,
            },
            AccountRow {
                id: row.10,
                name: row.11,
                scopes: row.12,
                is_active: row.13,
            },
        )
    }))
}

/// Record a key's use (`last_used_at`, `last_used_ip`).
pub async fn touch(pool: &MySqlPool, key_id: i64, ip: Option<&str>) -> sqlx::Result<()> {
    sqlx::query("UPDATE service_keys SET last_used_at = ?, last_used_ip = COALESCE(?, last_used_ip) WHERE id = ?")
        .bind(chrono::Utc::now().naive_utc())
        .bind(ip)
        .bind(key_id)
        .execute(pool)
        .await
        .map(|_| ())
}

/// Every account with its keys, oldest first (the operator view).
pub async fn accounts_with_keys(
    pool: &MySqlPool,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<AccountWithKeys>> {
    let accounts = sqlx::query_as::<_, (i64, String, String, bool, chrono::NaiveDateTime)>(
        "SELECT id, name, CAST(scopes AS CHAR) AS scopes, is_active, created_at \
         FROM service_accounts ORDER BY id ASC LIMIT ? OFFSET ?",
    )
    .bind(limit)
    .bind(skip)
    .fetch_all(pool)
    .await?;

    let mut result = Vec::with_capacity(accounts.len());
    for (id, name, scopes, is_active, created_at) in accounts {
        let keys = sqlx::query_as::<_, OperatorKeyRow>(
            "SELECT id, service_account_id, key_prefix, label, created_at, last_used_at, \
             last_used_ip, expires_at, revoked_at FROM service_keys \
             WHERE service_account_id = ? ORDER BY id ASC",
        )
        .bind(id)
        .fetch_all(pool)
        .await?;
        result.push(AccountWithKeys {
            id,
            name,
            scopes: serde_json::from_str::<Vec<String>>(&scopes).unwrap_or_default(),
            is_active,
            created_at,
            keys,
        });
    }
    Ok(result)
}

/// One account with its keys, by id.
pub async fn account_with_keys(
    pool: &MySqlPool,
    account_id: i64,
) -> sqlx::Result<Option<AccountWithKeys>> {
    let account = sqlx::query_as::<_, (i64, String, String, bool, chrono::NaiveDateTime)>(
        "SELECT id, name, CAST(scopes AS CHAR) AS scopes, is_active, created_at \
         FROM service_accounts WHERE id = ?",
    )
    .bind(account_id)
    .fetch_optional(pool)
    .await?;
    let Some((id, name, scopes, is_active, created_at)) = account else {
        return Ok(None);
    };
    let keys = sqlx::query_as::<_, OperatorKeyRow>(
        "SELECT id, service_account_id, key_prefix, label, created_at, last_used_at, \
         last_used_ip, expires_at, revoked_at FROM service_keys \
         WHERE service_account_id = ? ORDER BY id ASC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(Some(AccountWithKeys {
        id,
        name,
        scopes: serde_json::from_str::<Vec<String>>(&scopes).unwrap_or_default(),
        is_active,
        created_at,
        keys,
    }))
}

/// One account by its unique name.
pub async fn account_by_name(
    conn: &mut sqlx::MySqlConnection,
    name: &str,
) -> sqlx::Result<Option<AccountRow>> {
    sqlx::query_as::<_, AccountRow>(
        "SELECT id, name, CAST(scopes AS CHAR) AS scopes, is_active \
         FROM service_accounts WHERE name = ?",
    )
    .bind(name)
    .fetch_optional(conn)
    .await
}

/// Create the account or replace its scopes; answers the row and whether it was created.
///
/// Idempotent by name, exactly like the Python `upsert_account`: re-running a bootstrap command
/// must not duplicate an account, and a scope change is the only thing it may alter.
pub async fn upsert_account(
    conn: &mut sqlx::MySqlConnection,
    name: &str,
    scopes: &[String],
    description: Option<&str>,
) -> sqlx::Result<(AccountRow, bool)> {
    let existing = account_by_name(&mut *conn, name).await?;
    let scopes_json = serde_json::to_string(scopes).unwrap_or_else(|_| "[]".to_owned());
    let now = chrono::Utc::now().naive_utc();
    match existing {
        Some(row) => {
            sqlx::query(
                "UPDATE service_accounts SET scopes = ?, description = COALESCE(?, description), \
                 updated_at = ? WHERE id = ?",
            )
            .bind(&scopes_json)
            .bind(description)
            .bind(now)
            .bind(row.id)
            .execute(&mut *conn)
            .await?;
            let row = account_by_name(&mut *conn, name)
                .await?
                .ok_or(sqlx::Error::RowNotFound)?;
            Ok((row, false))
        }
        None => {
            sqlx::query(
                "INSERT INTO service_accounts (name, scopes, is_active, description, created_at, \
                 updated_at) VALUES (?, ?, 1, ?, ?, ?)",
            )
            .bind(name)
            .bind(&scopes_json)
            .bind(description)
            .bind(now)
            .bind(now)
            .execute(&mut *conn)
            .await?;
            let row = account_by_name(&mut *conn, name)
                .await?
                .ok_or(sqlx::Error::RowNotFound)?;
            Ok((row, true))
        }
    }
}

/// Store one minted key. Only `sha256(secret)` reaches the row; the plaintext never does.
pub async fn insert_key(
    conn: &mut sqlx::MySqlConnection,
    account_id: i64,
    key_prefix: &str,
    key_hash: &str,
    label: Option<&str>,
    expires_at: Option<chrono::NaiveDateTime>,
) -> sqlx::Result<i64> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO service_keys (service_account_id, key_prefix, key_hash, label, expires_at, \
         created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(account_id)
    .bind(key_prefix)
    .bind(key_hash)
    .bind(label)
    .bind(expires_at)
    .bind(now)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(result.last_insert_id() as i64)
}

/// Revoke the key with this public prefix.
///
/// `None` when no such key exists; otherwise the revocation timestamp the row now carries (an
/// older one when it had already been revoked), so the caller can say which case it was.
pub async fn revoke_by_prefix_conn(
    conn: &mut sqlx::MySqlConnection,
    prefix: &str,
) -> sqlx::Result<Option<chrono::NaiveDateTime>> {
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "UPDATE service_keys SET revoked_at = ?, updated_at = ? \
         WHERE key_prefix = ? AND revoked_at IS NULL",
    )
    .bind(now)
    .bind(now)
    .bind(prefix)
    .execute(&mut *conn)
    .await?;
    let row: Option<(Option<chrono::NaiveDateTime>,)> =
        sqlx::query_as("SELECT revoked_at FROM service_keys WHERE key_prefix = ?")
            .bind(prefix)
            .fetch_optional(conn)
            .await?;
    Ok(row.and_then(|(revoked_at,)| revoked_at))
}

pub async fn revoke_key(pool: &MySqlPool, key_id: i64) -> sqlx::Result<Option<OperatorKeyRow>> {
    let now = chrono::Utc::now().naive_utc();
    let affected =
        sqlx::query("UPDATE service_keys SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL")
            .bind(now)
            .bind(key_id)
            .execute(pool)
            .await?
            .rows_affected();
    if affected == 0 {
        return Ok(None);
    }
    sqlx::query_as::<_, OperatorKeyRow>(
        "SELECT id, service_account_id, key_prefix, label, created_at, last_used_at, \
         last_used_ip, expires_at, revoked_at FROM service_keys WHERE id = ?",
    )
    .bind(key_id)
    .fetch_optional(pool)
    .await
}
