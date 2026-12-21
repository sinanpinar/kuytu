//! `Moderator`: an authenticated member of staff, re-read from MySQL.
//!
//! Mirrors `require_role("moderator")`: moderators and admins pass, everyone else is refused with
//! the same sentence so the response does not describe the role model to a probing caller.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use kuytu_core::AppState;
use kuytu_core::error::ApiError;

use crate::repo::user as user_repo;
use crate::service::auth::user_id_from_bearer;

/// The acting moderator (or admin).
#[derive(Debug, Clone, Copy)]
pub struct Moderator(pub i64);

impl FromRequestParts<AppState> for Moderator {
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
        Ok(Self(user_id))
    }
}
