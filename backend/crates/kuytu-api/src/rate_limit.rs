//! The rate-limit layer.
//!
//! Two buckets run on the same request, exactly as in the Python application: `general` covers
//! every `/api/v1` route (with the provider webhooks exempt, because a busy payment provider must
//! not be throttled) and the route-specific buckets (`login`, `comment`, `export`, …) add their own,
//! stricter budget on top.
//!
//! **The bucket is keyed by route class, never by the literal path** (ADR-098). The inherited
//! `ip:path` key gave every story id its own 60-request budget, so a crawler walking the catalogue
//! was effectively unlimited: measured at 8 793 requests in 20 s with 59 allowed and 8 734
//! rejected, i.e. one fresh bucket per URL.
//!
//! Three inherited behaviours:
//!
//! * **fail open** — a Redis error or a settings read failure means "serve the request";
//! * **the master switch** — `RATE_LIMIT_ENABLED=false` disables every bucket;
//! * **headers on success too** — `X-RateLimit-*` is set on allowed responses so a client can see
//!   its remaining budget.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, MatchedPath, Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http::HeaderValue;
use kuytu_core::AppState;
use kuytu_core::error::ApiError;
use kuytu_core::rate_limit::{RateLimiter, rate_limit_headers};

use crate::extract::settings::snapshot_in;
use crate::service::settings::SettingsService;

/// One bucket's configuration, carried as the middleware's own state.
#[derive(Debug, Clone, Copy)]
pub struct Bucket {
    pub prefix: &'static str,
    pub exempt_prefixes: &'static [&'static str],
}

/// The client address the limiter keys on.
///
/// With `TRUST_PROXY_HEADERS` on, the **last** hop of `X-Forwarded-For` is used: earlier hops are
/// supplied by the caller and are therefore forgeable, which would hand every spoofed request a
/// fresh bucket (ADR-028).
pub(crate) fn client_identifier(request: &Request, trust_proxy: bool) -> String {
    if trust_proxy {
        if let Some(forwarded) = request.headers().get("x-forwarded-for") {
            if let Ok(value) = forwarded.to_str() {
                let last_hop = value.split(',').map(str::trim).rfind(|hop| !hop.is_empty());
                if let Some(last) = last_hop {
                    return last.to_owned();
                }
            }
        }
    }
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(address)| address.ip().to_string())
        .unwrap_or_else(|| "unknown".to_owned())
}

/// The path component of the bucket key: the **route class**, never the literal path.
///
/// `/stories/1/chapters` and `/stories/2/chapters` are one route and must share one budget. The
/// router's own template is the authoritative answer; a request that matched no route (a 404) has
/// no template, so its ids are collapsed by [`collapse_ids`] instead — otherwise scanning unknown
/// ids would mint a fresh bucket per URL.
pub(crate) fn route_class(request: &Request) -> String {
    match request.extensions().get::<MatchedPath>() {
        Some(matched) => matched.as_str().to_owned(),
        None => collapse_ids(request.uri().path()),
    }
}

/// Replace id-shaped path segments with `:id`, leaving literals (`me`, `refund`) alone.
pub(crate) fn collapse_ids(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if is_id_segment(segment) {
                ":id"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// A numeric id, a hex/uuid blob or a 36-character uuid.
fn is_id_segment(segment: &str) -> bool {
    if segment.is_empty() {
        return false;
    }
    let numeric = segment.chars().all(|c| c.is_ascii_digit());
    let hex = segment.len() >= 8 && segment.chars().all(|c| c.is_ascii_hexdigit());
    let uuid = segment.len() == 36
        && segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
    numeric || hex || uuid
}

/// Apply one bucket to a router.
pub async fn limit(
    State((state, bucket)): State<(AppState, Bucket)>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_owned();
    if bucket
        .exempt_prefixes
        .iter()
        .any(|prefix| path.starts_with(prefix))
    {
        return next.run(request).await;
    }

    // A settings read failure must not take the API down; the limiter is protection, not
    // correctness. The snapshot was installed by `extract::settings::snapshot`, so this is the same
    // map the handler will read — one query per request, not two (B-93, ADR-100).
    let settings = match snapshot_in(request.extensions()) {
        Some(settings) => settings,
        None => match SettingsService::load(&state.db).await {
            Ok(settings) => std::sync::Arc::new(settings),
            Err(error) => {
                tracing::warn!(error = %error, "rate limiter: settings unavailable, allowing request");
                return next.run(request).await;
            }
        },
    };
    if !settings.get_bool("RATE_LIMIT_ENABLED") {
        return next.run(request).await;
    }

    let limit = settings.rate_limit(bucket.prefix);
    let Ok(limit) = u64::try_from(limit) else {
        return next.run(request).await;
    };
    let Some(limiter) = RateLimiter::new(bucket.prefix, limit, 60) else {
        return next.run(request).await;
    };

    let identifier = format!(
        "{}:{}",
        client_identifier(&request, state.config.trust_proxy_headers),
        route_class(&request)
    );
    let mut redis = state.redis.clone();
    let result = match limiter.check(&mut redis, &identifier).await {
        Ok(result) => result,
        Err(error) => {
            tracing::warn!(error = %error, "rate limiter: Redis unavailable, allowing request");
            return next.run(request).await;
        }
    };

    if !result.allowed {
        return ApiError::rate_limited(result.reset_after, Some(result.limit)).into_response();
    }

    let mut response = next.run(request).await;
    for (name, value) in rate_limit_headers(&result) {
        if let (Ok(name), Ok(value)) = (
            name.parse::<http::HeaderName>(),
            HeaderValue::from_str(&value),
        ) {
            // A handler-set header wins (the Python middleware uses `setdefault`).
            if !response.headers().contains_key(&name) {
                response.headers_mut().insert(name, value);
            }
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exempt_prefix_is_recognised() {
        let bucket = Bucket {
            prefix: "general",
            exempt_prefixes: &["/api/v1/webhooks/"],
        };
        assert!(
            bucket
                .exempt_prefixes
                .iter()
                .any(|prefix| "/api/v1/webhooks/nowpayments".starts_with(prefix))
        );
        assert!(
            !bucket
                .exempt_prefixes
                .iter()
                .any(|prefix| "/api/v1/auth/login".starts_with(prefix))
        );
    }

    #[test]
    fn ids_collapse_so_a_catalogue_walk_shares_one_budget() {
        // The B-91 reproduction: these two paths used to be two buckets.
        assert_eq!(
            collapse_ids("/api/v1/stories/1/chapters"),
            collapse_ids("/api/v1/stories/2/chapters")
        );
        assert_eq!(
            collapse_ids("/api/v1/stories/17/chapters/93/unlock"),
            "/api/v1/stories/:id/chapters/:id/unlock"
        );
    }

    #[test]
    fn literals_are_not_mistaken_for_ids() {
        assert_eq!(collapse_ids("/api/v1/users/me"), "/api/v1/users/me");
        assert_eq!(collapse_ids("/api/v1/stories"), "/api/v1/stories");
        assert_eq!(
            collapse_ids("/api/v1/admin/orders/12/refund"),
            "/api/v1/admin/orders/:id/refund"
        );
    }

    #[test]
    fn id_shaped_segments_are_recognised() {
        assert!(is_id_segment("42"));
        assert!(is_id_segment("0123456789abcdef"));
        assert!(is_id_segment("3f2504e0-4f89-11d3-9a0c-0305e82c3301"));
        assert!(!is_id_segment("me"));
        assert!(!is_id_segment(""));
        assert!(!is_id_segment("stories"));
        // A slug is a name, not an id: it stays literal.
        assert!(!is_id_segment("the-unmasking"));
    }
}
