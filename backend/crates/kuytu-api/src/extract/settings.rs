//! `Settings`: the platform settings, loaded **once per request** (ADR-100).
//!
//! The limiter middleware and the handler both need the same map. Loading it twice per request was
//! the B-93 finding: one indexed query each, on a table that changes monthly. [`snapshot`] loads it
//! at the outermost layer of `/api/v1` and puts it in the request extensions; [`Settings`] reads it
//! from there, so every consumer in one request sees one consistent set of values.
//!
//! Two properties are deliberate:
//!
//! * **no staleness** — the snapshot is per request, not cached across requests, so an admin change
//!   applies to the very next request. A process-level cache with a TTL was rejected for exactly
//!   that reason (ADR-100).
//! * **a fallback, not a failure** — a handler mounted outside the layer (or a request whose load
//!   failed in the middleware) loads its own map. That keeps the limiter's fail-open behaviour and
//!   turns a database outage into the same 500 a handler answered before.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::Response;
use kuytu_core::AppState;
use kuytu_core::error::ApiError;

use crate::service::settings::SettingsService;

/// The request-scoped snapshot the middleware installs.
#[derive(Debug, Clone)]
pub struct SettingsSnapshot(pub Arc<SettingsService>);

/// The snapshot a request carries, if the middleware ran.
///
/// One helper for all five readers (the extractor, the limiter, the two identity extractors and the
/// service-key path): the lookup is what a unit test can pin without building an `AppState`.
pub fn snapshot_in(extensions: &axum::http::Extensions) -> Option<Arc<SettingsService>> {
    extensions
        .get::<SettingsSnapshot>()
        .map(|SettingsSnapshot(settings)| Arc::clone(settings))
}

/// Load the platform settings once and attach them to the request.
///
/// A failed load only logs: the request still runs, the limiter stays open (it skips limiting when
/// it has no map) and a handler that needs a value answers its own 500 — the behaviour before this
/// layer existed.
pub async fn snapshot(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    match SettingsService::load(&state.db).await {
        Ok(settings) => {
            request
                .extensions_mut()
                .insert(SettingsSnapshot(Arc::new(settings)));
        }
        Err(error) => {
            tracing::warn!(
                error = %error,
                "settings: snapshot unavailable; the limiter stays open and handlers load their own"
            );
        }
    }
    next.run(request).await
}

/// The platform settings an endpoint reads its tunables from.
///
/// Derefs to [`SettingsService`], so `settings.get_int("…")` reads the same as before this
/// extractor existed.
#[derive(Debug, Clone)]
pub struct Settings(pub Arc<SettingsService>);

impl Deref for Settings {
    type Target = SettingsService;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Settings {
    /// The snapshot's inner value, for a service that wants `&SettingsService`.
    pub fn service(&self) -> &SettingsService {
        &self.0
    }
}

impl FromRequestParts<AppState> for Settings {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(snapshot) = snapshot_in(&parts.extensions) {
            return Ok(Self(snapshot));
        }
        // No snapshot: this endpoint is outside the layer, or the middleware could not load. One
        // read, and the same error the handler answered before.
        SettingsService::load(&state.db)
            .await
            .map(|settings| Self(Arc::new(settings)))
            .map_err(ApiError::internal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn settings(pairs: &[(&str, &str)]) -> SettingsService {
        SettingsService::from_map(
            pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect::<HashMap<_, _>>(),
        )
    }

    /// A request without the middleware installed has no snapshot, and that must be *distinguishable*
    /// from a snapshot with no values — otherwise the extractor could not tell "not loaded" from
    /// "loaded, everything at its default".
    #[test]
    fn an_empty_extension_map_has_no_snapshot() {
        let extensions = axum::http::Extensions::new();
        assert!(snapshot_in(&extensions).is_none());
    }

    #[test]
    fn the_snapshot_is_shared_not_copied() {
        let extensions = {
            let mut request = Request::new(axum::body::Body::empty());
            request
                .extensions_mut()
                .insert(SettingsSnapshot(Arc::new(settings(&[(
                    "PAGINATION_MAX_LIMIT",
                    "7",
                )]))));
            request.into_parts().0.extensions
        };

        let first = snapshot_in(&extensions).expect("snapshot");
        let second = snapshot_in(&extensions).expect("snapshot");
        assert_eq!(first.get_int("PAGINATION_MAX_LIMIT"), 7);
        // One allocation per request, not one per consumer.
        assert!(Arc::ptr_eq(&first, &second));
    }

    /// The value a handler extracts is the value the middleware loaded, including a key that is not
    /// in the registry defaults: the snapshot is a plain map, not a second defaults table.
    #[test]
    fn an_overridden_value_survives_into_the_snapshot() {
        let extensions = {
            let mut request = Request::new(axum::body::Body::empty());
            request
                .extensions_mut()
                .insert(SettingsSnapshot(Arc::new(settings(&[(
                    "RATE_LIMIT_GENERAL_PER_MINUTE",
                    "77",
                )]))));
            request.into_parts().0.extensions
        };
        let snapshot = snapshot_in(&extensions).expect("snapshot");
        assert_eq!(snapshot.rate_limit("general"), 77);
    }
}
