//! Host-header allow list.
//!
//! Equivalent to Starlette's `TrustedHostMiddleware`: `*` allows everything, an exact entry
//! matches one hostname and `*.example.com` matches any subdomain (but not the bare domain).
//! A request whose `Host` is not allowed answers **400** with `Invalid host header`, which is
//! what the Python application returns — this guards against host-header poisoning, not
//! authorization.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::config::Config;

/// Reject a request whose `Host` header is not in `TRUSTED_HOSTS`.
pub async fn trusted_host(
    State(config): State<Arc<Config>>,
    request: Request,
    next: Next,
) -> Response {
    let allowed = config.trusted_hosts_list();
    if allowed.iter().any(|pattern| pattern == "*") {
        return next.run(request).await;
    }

    let host_header = request
        .headers()
        .get(http::header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    // Starlette strips the port the same way; an IPv6 literal is not supported by the Python
    // application either, so the behaviour is intentionally identical.
    let hostname = host_header.split(':').next().unwrap_or_default();

    if allowed
        .iter()
        .any(|pattern| host_matches(pattern, hostname))
    {
        next.run(request).await
    } else {
        (StatusCode::BAD_REQUEST, "Invalid host header").into_response()
    }
}

fn host_matches(pattern: &str, host: &str) -> bool {
    if pattern == host {
        return true;
    }
    match pattern.strip_prefix("*.") {
        Some(suffix) => host.ends_with(&format!(".{suffix}")),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exact_host_matches() {
        assert!(host_matches("api.example.com", "api.example.com"));
        assert!(!host_matches("api.example.com", "evil.example.com"));
    }

    #[test]
    fn a_wildcard_matches_subdomains_only() {
        assert!(host_matches("*.example.com", "api.example.com"));
        assert!(host_matches("*.example.com", "a.b.example.com"));
        assert!(!host_matches("*.example.com", "example.com"));
        assert!(!host_matches("*.example.com", "notexample.com"));
    }
}
