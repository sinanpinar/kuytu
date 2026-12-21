//! `VerifiedUser`: the account id a *write* endpoint may act for.
//!
//! Reading stays open — an unverified reader can browse, search and read published chapters.
//! Writing needs a confirmed address while `EMAIL_VERIFICATION_REQUIRED` is on, so the platform
//! never lets an unowned address accumulate content. Staff are exempt: an operator must never be
//! locked out of the moderation queue by a mail relay.
//!
//! The check reads the account from MySQL rather than the token, so a verification that happened
//! after the token was issued counts immediately.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use http::StatusCode;
use kuytu_core::AppState;
use kuytu_core::error::ApiError;

use crate::extract::settings::snapshot_in;
use crate::repo::user as user_repo;
use crate::service::auth::{account_block, user_id_from_bearer};
use crate::service::settings::SettingsService;

/// The authenticated, write-eligible account id.
#[derive(Debug, Clone, Copy)]
pub struct VerifiedUser(pub i64);

impl FromRequestParts<AppState> for VerifiedUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok());
        let user_id = user_id_from_bearer(&state.config, header)?;

        let user = user_repo::get_by_id(&state.db, user_id)
            .await
            .map_err(ApiError::internal)?
            .filter(|row| row.deleted_at.is_none())
            .ok_or_else(|| ApiError::unauthorized("Invalid or expired token"))?;

        // Reading is never gated, whatever endpoint this extractor sits on: several of them serve
        // both a read and a write (`GET /wallet` next to `POST /wallet/purchase`), and the rule is
        // about the operation, not the handler. The Python dependency does exactly this.
        if matches!(
            parts.method,
            http::Method::GET | http::Method::HEAD | http::Method::OPTIONS
        ) {
            return Ok(Self(user_id));
        }

        // A sanction must survive the access token it was issued before. `login` and `refresh` both
        // refuse a banned or suspended account (B-89), but a token minted minutes earlier is still
        // valid for its full 15 minutes — so the write gate re-reads the row and applies the *same*
        // rule. Skipping this turned a ban into "the next login is refused".
        if let Some(block) = account_block(&user) {
            return Err(block);
        }

        // Staff are always allowed to write.
        if user.email_verified_at.is_some() || user.role == "moderator" || user.role == "admin" {
            return Ok(Self(user_id));
        }

        // The snapshot the `/api/v1` layer installed: one settings read per request, shared with the
        // limiter and with the handler (B-93, ADR-100).
        let required = match snapshot_in(&parts.extensions) {
            Some(settings) => settings.get_bool("EMAIL_VERIFICATION_REQUIRED"),
            None => SettingsService::load(&state.db)
                .await
                .map_err(ApiError::internal)?
                .get_bool("EMAIL_VERIFICATION_REQUIRED"),
        };
        if !required {
            return Ok(Self(user_id));
        }

        Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "EMAIL_NOT_VERIFIED",
            "Confirm your e-mail address before posting, publishing or spending coins",
        ))
    }
}
