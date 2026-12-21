//! `OptionalUser`: the viewer's id when a token was sent, `None` for an anonymous read.
//!
//! A public endpoint that still personalises its answer (`GET /stories/{id}/social`, `GET /ads`)
//! needs to know *who* is asking without refusing anyone. An invalid token is still a 401 —
//! treating a broken credential as "anonymous" would silently hide a client bug.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use kuytu_core::AppState;
use kuytu_core::error::ApiError;

use crate::service::auth::user_id_from_bearer;

/// The viewer, if any.
#[derive(Debug, Clone, Copy)]
pub struct OptionalUser(pub Option<i64>);

impl FromRequestParts<AppState> for OptionalUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok());
        if header.is_none() {
            return Ok(Self(None));
        }
        let user_id = user_id_from_bearer(&state.config, header)?;
        Ok(Self(Some(user_id)))
    }
}
