//! `Admin`: an authenticated *and currently* authorized staff member.
//!
//! Mirrors `require_role("admin")` + `get_actor` in the Python application: the token names a user,
//! but the row is re-read, so a demoted or banned admin loses access immediately rather than when
//! the 15-minute token expires (systemPatterns invariant 1).

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use kuytu_core::AppState;
use kuytu_core::error::ApiError;

use crate::repo::user as user_repo;
use crate::service::auth::user_id_from_bearer;

/// The acting administrator.
#[derive(Debug, Clone, Copy)]
pub struct Admin(pub i64);

impl FromRequestParts<AppState> for Admin {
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
        if user.role != "admin" {
            return Err(ApiError::forbidden(
                "You do not have permission for this action",
            ));
        }
        Ok(Self(user_id))
    }
}
