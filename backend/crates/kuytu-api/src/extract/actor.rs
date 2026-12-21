//! `Actor`: the caller of a moderation endpoint — a human moderator/admin or a service key.
//!
//! The Python dependency (`get_moderation_actor`) accepts exactly one identity: a request with both
//! `Authorization` and `X-Service-Key` is refused, because falling back to the weaker of two
//! identities is how an automation ends up attributed to a person.
//!
//! A service key is a *machine*: it can only do what its scopes name, it never counts as a human
//! (claim/release/reopen are reserved), and its audit entries carry `service_account_id`.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use kuytu_core::AppState;
use kuytu_core::error::ApiError;
use kuytu_core::rate_limit::RateLimiter;

use crate::extract::settings::snapshot_in;
use crate::rate_limit::{client_identifier, route_class};
use crate::repo::service_account as account_repo;
use crate::repo::user as user_repo;
use crate::service::auth::user_id_from_bearer;
use crate::service::settings::SettingsService;

/// The header a machine presents.
const SERVICE_KEY_HEADER: &str = "x-service-key";
/// How often `last_used_at` is refreshed per key.
const TOUCH_INTERVAL_SECONDS: u64 = 60;

/// Who is acting.
#[derive(Debug, Clone)]
pub struct Actor {
    pub user_id: Option<i64>,
    pub service_account_id: Option<i64>,
    pub service_key_id: Option<i64>,
    pub role: String,
    pub scopes: Vec<String>,
}

impl Actor {
    /// A human moderator or admin.
    fn human(user_id: i64, role: String) -> Self {
        Self {
            user_id: Some(user_id),
            service_account_id: None,
            service_key_id: None,
            role,
            scopes: Vec::new(),
        }
    }

    /// True when the caller is a service key.
    pub fn automated(&self) -> bool {
        self.service_account_id.is_some()
    }

    /// Refuse a service key that does not hold `scope`; a human is never scoped.
    pub fn require_scope(&self, scope: &str) -> Result<(), ApiError> {
        if self.automated() && !self.scopes.iter().any(|held| held == scope) {
            return Err(ApiError::forbidden(format!(
                "This service key lacks the {scope} scope"
            )));
        }
        Ok(())
    }

    /// The user id, refusing a machine (claim/release/reopen are human actions).
    pub fn human_user_id(&self) -> Result<i64, ApiError> {
        if self.automated() {
            return Err(ApiError::forbidden(
                "This action is reserved for human moderators",
            ));
        }
        self.user_id
            .ok_or_else(|| ApiError::forbidden("This action is reserved for human moderators"))
    }

    /// `(actor_id, service_account_id)` for an audit row.
    pub fn audit_actor(&self) -> (Option<i64>, Option<i64>) {
        (self.user_id, self.service_account_id)
    }
}

/// `sha256(secret)` in hex — what the database stores instead of the secret.
fn hash_secret(secret: &str) -> String {
    kuytu_core::crypto::sha256_hex(secret)
}

/// Split `svc_<prefix>_<secret>` into `("svc_<prefix>", secret)`; `None` when malformed.
fn split_key(value: &str) -> Option<(String, String)> {
    let mut parts = value.trim().splitn(3, '_');
    let kind = parts.next()?;
    let prefix = parts.next()?;
    let secret = parts.next()?;
    if kind != "svc" || prefix.is_empty() || secret.is_empty() {
        return None;
    }
    Some((format!("svc_{prefix}"), secret.to_owned()))
}

/// Compare two hex digests without leaking where they differ.
fn constant_time_eq(left: &str, right: &str) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.bytes()
        .zip(right.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

impl FromRequestParts<AppState> for Actor {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let service_key = parts
            .headers
            .get(SERVICE_KEY_HEADER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let bearer = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);

        if service_key.is_some() && bearer.is_some() {
            return Err(ApiError::unauthorized(
                "Send either X-Service-Key or Authorization, never both",
            ));
        }

        if let Some(presented) = service_key {
            return authenticate_service_key(parts, state, &presented).await;
        }

        let user_id = user_id_from_bearer(&state.config, bearer.as_deref())?;
        let user = user_repo::get_by_id(&state.db, user_id)
            .await
            .map_err(ApiError::internal)?
            .filter(|user| user.deleted_at.is_none())
            .ok_or_else(|| ApiError::unauthorized("Invalid or expired token"))?;
        if !user.is_active || user.banned_at.is_some() {
            return Err(ApiError::forbidden("Your account has been disabled"));
        }
        if user.role != "moderator" && user.role != "admin" {
            return Err(ApiError::forbidden(
                "You do not have permission for this action",
            ));
        }
        Ok(Actor::human(user_id, user.role))
    }
}

/// Resolve `X-Service-Key` into an actor, applying its own rate-limit bucket.
async fn authenticate_service_key(
    parts: &Parts,
    state: &AppState,
    presented: &str,
) -> Result<Actor, ApiError> {
    let generic = || ApiError::unauthorized("Invalid or unknown service key");
    let (prefix, secret) = split_key(presented).ok_or_else(generic)?;
    let (key, account) = account_repo::key_by_prefix(&state.db, &prefix)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(generic)?;

    if !constant_time_eq(&key.key_hash, &hash_secret(&secret)) {
        return Err(generic());
    }
    let now = chrono::Utc::now().naive_utc();
    if key.revoked_at.is_some() {
        return Err(generic());
    }
    if key.expires_at.is_some_and(|expires| expires <= now) {
        return Err(generic());
    }
    if !account.is_active {
        return Err(ApiError::unauthorized("This service account is disabled"));
    }

    // Own bucket: an automation must not be able to drain the human budget. The snapshot the
    // `/api/v1` layer installed is reused, so this costs no second query (B-93, ADR-100).
    let settings = match snapshot_in(&parts.extensions) {
        Some(settings) => settings,
        None => SettingsService::load(&state.db)
            .await
            .map(std::sync::Arc::new)
            .unwrap_or_else(|error| {
                tracing::warn!(error = %error, "service key: settings unavailable, skipping limiter");
                std::sync::Arc::new(SettingsService::from_map(Default::default()))
            }),
    };
    apply_service_limit(parts, state, &settings).await?;

    touch_usage(state, key.id, parts).await;

    Ok(Actor {
        user_id: None,
        service_account_id: Some(account.id),
        service_key_id: Some(key.id),
        role: "service".to_owned(),
        scopes: serde_json::from_str::<Vec<String>>(&account.scopes).unwrap_or_default(),
    })
}

/// The `service_key` bucket, keyed by client + path like the Python dependency.
async fn apply_service_limit(
    parts: &Parts,
    state: &AppState,
    settings: &SettingsService,
) -> Result<(), ApiError> {
    if !settings.get_bool("RATE_LIMIT_ENABLED") {
        return Ok(());
    }
    let Ok(limit) = u64::try_from(settings.rate_limit("service_key")) else {
        return Ok(());
    };
    let Some(limiter) = RateLimiter::new("service_key", limit, 60) else {
        return Ok(());
    };
    let request = request_view(parts);
    // Keyed on the route class, like the general bucket: a service key must not get a fresh budget
    // per story id (B-91, ADR-098).
    let identifier = format!(
        "{}:{}",
        client_identifier(&request, state.config.trust_proxy_headers),
        route_class(&request)
    );
    let mut redis = state.redis.clone();
    match limiter.check(&mut redis, &identifier).await {
        Ok(result) if !result.allowed => Err(ApiError::rate_limited(
            result.reset_after,
            Some(result.limit),
        )),
        Ok(_) => Ok(()),
        Err(error) => {
            tracing::warn!(error = %error, "service key limiter: Redis unavailable");
            Ok(())
        }
    }
}

/// Refreshes `last_used_at`/`last_used_ip` at most once a minute, and never blocks the request.
async fn touch_usage(state: &AppState, key_id: i64, parts: &Parts) {
    let throttle_key = format!("servicekey:touch:{key_id}");
    let mut redis = state.redis.clone();
    let fresh: Result<Option<String>, _> = ::redis::cmd("SET")
        .arg(&throttle_key)
        .arg("1")
        .arg("NX")
        .arg("EX")
        .arg(TOUCH_INTERVAL_SECONDS)
        .query_async(&mut redis)
        .await;
    if matches!(fresh, Ok(None)) {
        return;
    }
    let request = request_view(parts);
    let ip = client_identifier(&request, state.config.trust_proxy_headers);
    if let Err(error) = account_repo::touch(&state.db, key_id, Some(&ip)).await {
        tracing::warn!(error = %error, "service key: could not record usage");
    }
}

/// Build the small request view [`client_identifier`] needs: headers plus the peer address.
fn request_view(parts: &Parts) -> axum::extract::Request {
    let mut request = axum::extract::Request::new(axum::body::Body::empty());
    *request.headers_mut() = parts.headers.clone();
    request.extensions_mut().extend(parts.extensions.clone());
    request
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_splits_into_its_public_and_secret_halves() {
        assert_eq!(
            split_key("svc_abc123_secret-value"),
            Some(("svc_abc123".to_owned(), "secret-value".to_owned()))
        );
        assert_eq!(split_key("svc_abc"), None);
        assert_eq!(split_key("nope_abc_def"), None);
    }

    #[test]
    fn the_digest_matches_the_python_hash() {
        // `hashlib.sha256(b"hello").hexdigest()` — the value the Python service stores.
        assert_eq!(
            hash_secret("hello"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
}
