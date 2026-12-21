//! The Redis code-challenge store.
//!
//! Port of `AuthService._write_code` / `_read_challenge` / `_verify_code`. The security property
//! is the same one the Python service documents: **the plain code never reaches Redis**. What is
//! stored is `HMAC-SHA256(JWT_SECRET, "{binding}:{code}")` next to the payload, so a Redis dump
//! cannot be replayed and a code issued for one sign-up cannot verify another.
//!
//! Attempt accounting is part of the contract: a wrong code burns one attempt, the last attempt
//! deletes the entry, and a rewrite keeps the *remaining* TTL instead of extending the life of a
//! challenge the reader has already fumbled.

use kuytu_core::crypto::{
    generate_verification_code, hash_verification_code, verification_code_matches,
};
use kuytu_core::error::ApiError;
use redis::AsyncCommands;
use redis::aio::ConnectionManager;
use serde_json::{Map, Value};

/// How a submitted code compared to the stored one.
#[derive(Debug, PartialEq, Eq)]
pub enum CodeOutcome {
    /// The code matched; the payload is returned and the entry is gone.
    Verified(Box<Map<String, Value>>),
    /// The code was wrong; the attempt budget still has room.
    Invalid,
    /// The code was wrong and the budget is spent; the entry was deleted.
    Locked,
    /// No challenge exists (expired, never issued, or already used).
    Missing,
}

/// Write a fresh code for `key` and return the plain code.
///
/// `Ok(None)` means Redis refused the write; the caller turns that into the 503 the Python
/// service raises (`VERIFICATION_UNAVAILABLE`) rather than pretending a message was sent.
pub async fn write_code(
    redis: &mut ConnectionManager,
    key: &str,
    binding: &str,
    payload: &Map<String, Value>,
    jwt_secret: &str,
    ttl_seconds: i64,
) -> Result<Option<String>, ApiError> {
    let code = generate_verification_code().map_err(ApiError::internal)?;

    let mut data = payload.clone();
    data.insert(
        "digest".to_owned(),
        Value::String(hash_verification_code(jwt_secret, binding, &code)),
    );
    data.insert("attempts".to_owned(), Value::from(0));

    let encoded = serde_json::to_string(&data).map_err(ApiError::internal)?;
    let written: Result<(), redis::RedisError> =
        redis.set_ex(key, encoded, ttl_seconds.max(1) as u64).await;
    match written {
        Ok(()) => Ok(Some(code)),
        Err(error) => {
            tracing::warn!(error = %error, "verification code could not be stored");
            Ok(None)
        }
    }
}

/// The stored payload of a live challenge, without spending an attempt.
pub async fn read_challenge(
    redis: &mut ConnectionManager,
    key: &str,
) -> Result<Option<Map<String, Value>>, ApiError> {
    let raw: Option<String> = redis.get(key).await.map_err(ApiError::internal)?;
    let Some(raw) = raw else {
        return Ok(None);
    };
    match serde_json::from_str::<Value>(&raw) {
        Ok(Value::Object(map)) => Ok(Some(map)),
        Ok(_) => {
            let _: Result<(), _> = redis.del(key).await;
            Ok(None)
        }
        Err(_) => {
            let _: Result<(), _> = redis.del(key).await;
            Ok(None)
        }
    }
}

/// Check a submitted code against a stored challenge.
pub async fn verify_code(
    redis: &mut ConnectionManager,
    key: &str,
    binding: &str,
    code: &str,
    jwt_secret: &str,
    max_attempts: i64,
) -> Result<CodeOutcome, ApiError> {
    let Some(mut payload) = read_challenge(redis, key).await? else {
        return Ok(CodeOutcome::Missing);
    };

    let digest = payload
        .get("digest")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let attempts = payload.get("attempts").and_then(Value::as_i64).unwrap_or(0);

    if verification_code_matches(jwt_secret, binding, code.trim(), &digest) {
        let _: Result<(), _> = redis.del(key).await;
        return Ok(CodeOutcome::Verified(Box::new(payload)));
    }

    let attempts = attempts + 1;
    if attempts >= max_attempts {
        let _: Result<(), _> = redis.del(key).await;
        return Ok(CodeOutcome::Locked);
    }

    // Keep the *remaining* life: rewriting with the full TTL would hand a fumbling reader a
    // fresh window on every wrong guess.
    let ttl: i64 = redis.ttl(key).await.map_err(ApiError::internal)?;
    payload.insert("attempts".to_owned(), Value::from(attempts));
    let encoded = serde_json::to_string(&payload).map_err(ApiError::internal)?;
    let _: () = redis
        .set_ex(key, encoded, ttl.max(1) as u64)
        .await
        .map_err(ApiError::internal)?;
    Ok(CodeOutcome::Invalid)
}

/// Delete a challenge (a failed delivery must not leave a reservation behind).
pub async fn drop_challenge(redis: &mut ConnectionManager, key: &str) -> Result<(), ApiError> {
    let _: Result<(), _> = redis.del(key).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outcome_is_distinguishable() {
        assert_eq!(CodeOutcome::Invalid, CodeOutcome::Invalid);
        assert_ne!(CodeOutcome::Invalid, CodeOutcome::Locked);
        assert_ne!(CodeOutcome::Missing, CodeOutcome::Invalid);
    }
}
