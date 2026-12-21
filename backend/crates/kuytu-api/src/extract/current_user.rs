//! `CurrentUser`: the account id a bearer token names.
//!
//! Deliberately thin — it validates the token and hands back an id, nothing else. Whether that
//! account still exists, is active and may perform the action is decided by the service, which
//! reads the row. A handler therefore cannot accidentally trust a claim.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use kuytu_core::AppState;
use kuytu_core::error::ApiError;

use crate::service::auth::user_id_from_bearer;

/// The authenticated account id.
#[derive(Debug, Clone, Copy)]
pub struct CurrentUser(pub i64);

impl FromRequestParts<AppState> for CurrentUser {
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
        Ok(Self(user_id))
    }
}
