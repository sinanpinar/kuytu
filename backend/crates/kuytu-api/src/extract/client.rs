//! `ClientMeta`: who is asking, for the best-effort counters that need a stable visitor identity.
//!
//! The client identifier follows the **same rule as the rate limiter** (ADR-028): the last
//! `X-Forwarded-For` hop when proxy headers are trusted, otherwise the peer address. Reusing that
//! rule means the view dedupe gate and the limiter bucket agree on who "one client" is.

use std::convert::Infallible;

use axum::extract::FromRequestParts;
use axum::http::header::USER_AGENT;
use axum::http::request::Parts;
use kuytu_core::AppState;

/// The client address rule and user agent of one request.
#[derive(Debug, Clone)]
pub struct ClientMeta {
    /// The resolved client identifier (never logged or stored in full; hashed by the caller).
    pub identifier: String,
    pub user_agent: String,
}

impl FromRequestParts<AppState> for ClientMeta {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        // `client_identifier` reads headers and the `ConnectInfo` extension, so hand it the same
        // view of the request the limiter middleware gets.
        let mut request = axum::extract::Request::new(axum::body::Body::empty());
        *request.headers_mut() = parts.headers.clone();
        request.extensions_mut().extend(parts.extensions.clone());
        Ok(Self {
            identifier: crate::rate_limit::client_identifier(
                &request,
                state.config.trust_proxy_headers,
            ),
            user_agent: parts
                .headers
                .get(USER_AGENT)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned(),
        })
    }
}
