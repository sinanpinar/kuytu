//! Authentication rules: credential check, session creation, refresh rotation.
//!
//! Port of `app/services/auth.py` for the W1 slice. Two invariants are carried over verbatim
//! because they are security properties, not implementation details:
//!
//! * **Every credential failure is generic.** An unknown address, an unknown username and a wrong
//!   password all answer the same sentence, so login cannot enumerate accounts.
//! * **A refresh token is single-use, with a grace window.** Rotation deletes the old key and
//!   caches the new pair under `refresh_grace:{old}` for a few seconds, so parallel tabs (and the
//!   BFF's two calls) get the same pair instead of being mistaken for theft. Outside that window
//!   a replay is reuse: the whole family is revoked.

use chrono::Utc;
use kuytu_core::config::Config;
use kuytu_core::crypto::{
    create_access_token, generate_token, try_decode_access_token, verify_password,
};
use kuytu_core::error::ApiError;
use redis::AsyncCommands;
use redis::aio::ConnectionManager;
use serde::{Deserialize, Serialize};
use sqlx::MySqlPool;

use crate::repo::user as user_repo;
use crate::service::settings::SettingsService;

/// The record stored at `refresh_token:{token}`.
#[derive(Debug, Serialize, Deserialize)]
pub struct RefreshPayload {
    pub user_id: i64,
    pub role: String,
    pub family: String,
    pub seq: i64,
}

/// The pair cached at `refresh_grace:{token}` after a rotation.
#[derive(Debug, Serialize, Deserialize)]
pub struct GracePayload {
    pub user_id: i64,
    pub role: String,
    pub access_token: String,
    pub refresh_token: String,
}

/// A refusal that must reach the client as a 401 with the documented envelope.
fn unauthorized(message: &str) -> ApiError {
    ApiError::unauthorized(message)
}

fn invalid_credentials() -> ApiError {
    unauthorized("Invalid credentials")
}

fn invalid_refresh() -> ApiError {
    unauthorized("Invalid or expired refresh token")
}

/// Why this account may not act, or `None` when it may.
///
/// **One definition, three callers**: `login`, `refresh` and the `VerifiedUser` extractor. A sanction
/// that only one of them enforced was the B-89 defect — a banned account refreshed a token and kept
/// writing and spending for the refresh lifetime (30 days, rolling). The status is **401 everywhere**
/// (not 403) because the client's answer to it is the same in all three places: end the session and
/// show the sign-in screen. A 403 would leave a banned reader clicking through a UI that fails on
/// every action.
///
/// Reading is deliberately not gated: an unverified or merely suspended reader may still browse
/// (see [`crate::extract::verified`]).
pub fn account_block(user: &crate::model::user::UserRow) -> Option<ApiError> {
    // The account order matters: a ban clears `is_active` too, so the ban sentence would otherwise
    // never be reached and an operator would see "not active" for an account they banned.
    if user.banned_at.is_some() {
        return Some(unauthorized("Your account has been permanently disabled"));
    }
    if let Some(until) = user.suspended_until
        && until > Utc::now().naive_utc()
    {
        return Some(unauthorized("Your account has been temporarily suspended"));
    }
    if !user.is_active {
        return Some(unauthorized("Your account is not active"));
    }
    None
}

/// Both Redis keys a rotation touches, so the call sites never compose them by hand.
fn token_key(token: &str) -> String {
    format!("refresh_token:{token}")
}

fn grace_key(token: &str) -> String {
    format!("refresh_grace:{token}")
}

fn family_key(user_id: i64, family: &str) -> String {
    format!("refresh_family:{user_id}:{family}")
}

/// Store a fresh refresh token and return it. The token is 128 hex characters, exactly what
/// `secrets.token_hex(64)` produced, so an existing client sees no length change.
pub async fn create_refresh_token(
    redis: &mut ConnectionManager,
    user_id: i64,
    role: &str,
    family: Option<&str>,
    seq: i64,
    ttl_seconds: i64,
) -> Result<String, ApiError> {
    let token = generate_token(64).map_err(ApiError::internal)?;
    let payload = RefreshPayload {
        user_id,
        role: role.to_owned(),
        family: family
            .map(str::to_owned)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        seq,
    };
    let encoded = serde_json::to_string(&payload).map_err(ApiError::internal)?;
    redis
        .set_ex::<_, _, ()>(token_key(&token), encoded, ttl_seconds.max(1) as u64)
        .await
        .map_err(ApiError::internal)?;
    Ok(token)
}

/// Verify a password without blocking the async runtime (bcrypt at cost 12 is ~250 ms of CPU).
async fn password_matches(password: String, hash: String) -> Result<bool, ApiError> {
    tokio::task::spawn_blocking(move || verify_password(&password, &hash))
        .await
        .map_err(ApiError::internal)
}

/// Authenticate an identifier (address or username) and open a session.
///
/// A username can never contain `@` (the registration pattern forbids it), so the two lookups
/// are unambiguous.
pub async fn login(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    settings: &SettingsService,
    config: &Config,
    identifier: &str,
    password: &str,
) -> Result<(crate::model::user::UserRow, String, String), ApiError> {
    let identifier = identifier.trim();
    let found = if identifier.contains('@') {
        user_repo::get_by_email(pool, identifier).await
    } else {
        user_repo::get_by_username(pool, identifier).await
    }
    .map_err(ApiError::internal)?;

    let Some(user) = found else {
        return Err(invalid_credentials());
    };

    if !password_matches(password.to_owned(), user.password_hash.clone()).await? {
        return Err(invalid_credentials());
    }

    // The account state is checked *after* the password, so a disabled account is only revealed
    // to someone who already knows the credentials.
    if let Some(block) = account_block(&user) {
        return Err(block);
    }

    let access_token = create_access_token(
        user.id,
        &user.role,
        settings.get_int("ACCESS_TOKEN_EXPIRE_MINUTES"),
        &config.jwt_secret,
    )
    .map_err(ApiError::internal)?;

    let refresh_token = create_refresh_token(
        redis,
        user.id,
        &user.role,
        None,
        0,
        settings.refresh_token_seconds(),
    )
    .await?;

    Ok((user, access_token, refresh_token))
}

/// Return the pair cached for an already-rotated token, when still inside the grace window.
async fn read_grace(
    redis: &mut ConnectionManager,
    token: &str,
) -> Result<Option<GracePayload>, ApiError> {
    let raw: Option<String> = redis
        .get(grace_key(token))
        .await
        .map_err(ApiError::internal)?;
    Ok(raw.and_then(|value| serde_json::from_str(&value).ok()))
}

/// Rotate a refresh token.
///
/// Returns `(access_token, refresh_token)`. The new access token carries the **current** role
/// from the database: the role stored with the refresh token is from sign-in time, so reusing it
/// would keep a demoted moderator's claim alive until the next sign-in.
pub async fn refresh(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    settings: &SettingsService,
    config: &Config,
    presented: &str,
) -> Result<(String, String), ApiError> {
    // 1. Inside the grace window every caller sees the same rotated pair.
    if let Some(cached) = read_grace(redis, presented).await? {
        return Ok((cached.access_token, cached.refresh_token));
    }

    // 2. Atomic take: two concurrent requests can never both rotate the same token.
    let taken: Option<String> = redis::cmd("GETDEL")
        .arg(token_key(presented))
        .query_async(redis)
        .await
        .map_err(ApiError::internal)?;

    let Some(raw) = taken else {
        // Another process may have rotated it microseconds ago; wait for its grace entry rather
        // than reporting theft on a legitimate race.
        for _ in 0..10 {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            if let Some(cached) = read_grace(redis, presented).await? {
                return Ok((cached.access_token, cached.refresh_token));
            }
        }
        return Err(invalid_refresh());
    };

    let payload: RefreshPayload = serde_json::from_str(&raw).map_err(|_| invalid_refresh())?;

    // 3. The account still has to exist, and it still has to be allowed to act.
    //
    // A deleted account ends the session. A **sanctioned** account ends it too: without this check a
    // ban stopped only the next login, while the account refreshed its way to a fresh access token
    // every 15 minutes and kept writing, commenting and buying coins (B-89). The family is revoked
    // here as well, so the token cannot be presented again even if the row is lifted and re-applied.
    let Some(user) = user_repo::get_by_id(pool, payload.user_id)
        .await
        .map_err(ApiError::internal)?
    else {
        return Err(invalid_refresh());
    };
    if let Some(block) = account_block(&user) {
        revoke_family(redis, &payload.family).await?;
        return Err(block);
    }
    let role = user.role;

    // 4. Reuse detection: a token whose family has already advanced is a replay.
    let family = family_key(payload.user_id, &payload.family);
    let last_seq: Option<String> = redis.get(&family).await.map_err(ApiError::internal)?;
    if let Some(last) = last_seq {
        if last
            .parse::<i64>()
            .map(|seq| seq > payload.seq)
            .unwrap_or(false)
        {
            let _: Result<(), _> = redis.del(&family).await;
            revoke_family(redis, &payload.family).await?;
            return Err(unauthorized("Token reuse detected"));
        }
    }

    let access_token = create_access_token(
        payload.user_id,
        &role,
        settings.get_int("ACCESS_TOKEN_EXPIRE_MINUTES"),
        &config.jwt_secret,
    )
    .map_err(ApiError::internal)?;

    let new_seq = payload.seq + 1;
    let new_refresh = create_refresh_token(
        redis,
        payload.user_id,
        &role,
        Some(&payload.family),
        new_seq,
        settings.refresh_token_seconds(),
    )
    .await?;

    let _: () = redis
        .set_ex(
            &family,
            new_seq.to_string(),
            settings.refresh_token_seconds().max(1) as u64,
        )
        .await
        .map_err(ApiError::internal)?;

    // 5. Publish the grace entry last: a reader that finds it can rely on the pair existing.
    let grace = GracePayload {
        user_id: payload.user_id,
        role,
        access_token: access_token.clone(),
        refresh_token: new_refresh.clone(),
    };
    let encoded = serde_json::to_string(&grace).map_err(ApiError::internal)?;
    let _: () = redis
        .set_ex(
            grace_key(presented),
            encoded,
            settings.get_int("REFRESH_TOKEN_GRACE_SECONDS").max(1) as u64,
        )
        .await
        .map_err(ApiError::internal)?;

    Ok((access_token, new_refresh))
}

/// Every key matching a pattern, using `SCAN` (never `KEYS`, which blocks Redis).
async fn scan_keys(redis: &mut ConnectionManager, pattern: &str) -> Result<Vec<String>, ApiError> {
    let mut cursor: u64 = 0;
    let mut keys: Vec<String> = Vec::new();
    loop {
        let (next, batch): (u64, Vec<String>) = redis::cmd("SCAN")
            .arg(cursor)
            .arg("MATCH")
            .arg(pattern)
            .arg("COUNT")
            .arg(500)
            .query_async(redis)
            .await
            .map_err(ApiError::internal)?;
        keys.extend(batch);
        cursor = next;
        if cursor == 0 {
            return Ok(keys);
        }
    }
}

/// Revoke every refresh token that belongs to one rotation family.
async fn revoke_family(redis: &mut ConnectionManager, family: &str) -> Result<(), ApiError> {
    for key in scan_keys(redis, "refresh_token:*").await? {
        let raw: Option<String> = redis.get(&key).await.map_err(ApiError::internal)?;
        let belongs = raw
            .and_then(|value| serde_json::from_str::<RefreshPayload>(&value).ok())
            .map(|payload| payload.family == family)
            .unwrap_or(false);
        if belongs {
            let _: Result<(), _> = redis.del(&key).await;
        }
    }
    Ok(())
}

/// Revoke one refresh token and any grace entry it issued.
pub async fn logout(redis: &mut ConnectionManager, presented: &str) -> Result<(), ApiError> {
    let _: Result<(), _> = redis.del(token_key(presented)).await;
    for key in scan_keys(redis, "refresh_grace:*").await? {
        let raw: Option<String> = redis.get(&key).await.map_err(ApiError::internal)?;
        let issued_to_this_token = raw
            .and_then(|value| serde_json::from_str::<GracePayload>(&value).ok())
            .map(|payload| payload.refresh_token == presented)
            .unwrap_or(false);
        if issued_to_this_token {
            let _: Result<(), _> = redis.del(&key).await;
        }
    }
    Ok(())
}

/// Revoke every session of one account (password change, reset, explicit sign-out everywhere).
pub async fn logout_all(redis: &mut ConnectionManager, user_id: i64) -> Result<(), ApiError> {
    for key in scan_keys(redis, "refresh_token:*").await? {
        let raw: Option<String> = redis.get(&key).await.map_err(ApiError::internal)?;
        let belongs = raw
            .and_then(|value| serde_json::from_str::<RefreshPayload>(&value).ok())
            .map(|payload| payload.user_id == user_id)
            .unwrap_or(false);
        if belongs {
            let _: Result<(), _> = redis.del(&key).await;
        }
    }
    for key in scan_keys(redis, "refresh_grace:*").await? {
        let raw: Option<String> = redis.get(&key).await.map_err(ApiError::internal)?;
        let belongs = raw
            .and_then(|value| serde_json::from_str::<GracePayload>(&value).ok())
            .map(|payload| payload.user_id == user_id)
            .unwrap_or(false);
        if belongs {
            let _: Result<(), _> = redis.del(&key).await;
        }
    }
    Ok(())
}

/// Resolve the account id a bearer token names.
///
/// The `role` claim is never used for authorization: every privileged path re-reads the account
/// from MySQL (systemPatterns invariant 1). Only `sub` is taken from the token here.
pub fn user_id_from_bearer(config: &Config, header: Option<&str>) -> Result<i64, ApiError> {
    let Some(value) = header else {
        return Err(unauthorized("Invalid or missing token"));
    };
    let Some(token) = value.strip_prefix("Bearer ") else {
        return Err(unauthorized("Invalid or missing token"));
    };
    let claims = try_decode_access_token(token.trim(), &config.jwt_secret)
        .ok_or_else(|| unauthorized("Invalid or expired token"))?;
    claims
        .sub
        .parse::<i64>()
        .map_err(|_| unauthorized("Invalid token payload"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_redis_key_layout_is_unchanged() {
        assert_eq!(token_key("abc"), "refresh_token:abc");
        assert_eq!(grace_key("abc"), "refresh_grace:abc");
        assert_eq!(family_key(7, "fam"), "refresh_family:7:fam");
    }

    #[test]
    fn a_python_written_payload_deserialises() {
        // Exactly what `json.dumps({"user_id": …, "role": …, "family": …, "seq": 0})` produces.
        let raw = r#"{"user_id": 1, "role": "admin", "family": "f-1", "seq": 0}"#;
        let payload: RefreshPayload = serde_json::from_str(raw).expect("parses");
        assert_eq!(payload.user_id, 1);
        assert_eq!(payload.seq, 0);
    }

    #[test]
    fn a_grace_payload_round_trips() {
        let grace = GracePayload {
            user_id: 2,
            role: "author".to_owned(),
            access_token: "a".to_owned(),
            refresh_token: "r".to_owned(),
        };
        let encoded = serde_json::to_string(&grace).expect("serialises");
        let back: GracePayload = serde_json::from_str(&encoded).expect("parses");
        assert_eq!(back.refresh_token, "r");
    }
}
