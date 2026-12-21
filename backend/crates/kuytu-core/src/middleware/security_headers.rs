//! Hardening headers on every response, including errors and 404s.
//!
//! Mirrors `app/core/security_headers.py`: the same header set, the same restrictive CSP for
//! every response, HSTS in production (or when forced) and no `Server` header advertising the
//! stack.
//!
//! **One CSP, no exception.** The Python build relaxed it for the Swagger/ReDoc consoles. The Rust
//! server mounts neither page — `/openapi.json` is the only documentation surface and it is JSON,
//! which a script-src restriction cannot affect — so the relaxed policy and its path check were
//! removed rather than left as unreachable code that silently widened the header (ADR-080).

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use http::HeaderName;
use http::HeaderValue;

use crate::config::Config;

const API_CSP: &str =
    "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Headers every response carries, unless the handler already set one.
const BASE_HEADERS: &[(&str, &str)] = &[
    ("x-content-type-options", "nosniff"),
    ("x-frame-options", "DENY"),
    ("referrer-policy", "no-referrer"),
    (
        "permissions-policy",
        "geolocation=(), microphone=(), camera=(), payment=()",
    ),
    ("cross-origin-resource-policy", "same-site"),
    ("x-permitted-cross-domain-policies", "none"),
];

/// Attach the hardening headers to whatever the inner stack produced.
pub async fn security_headers(
    State(config): State<Arc<Config>>,
    request: Request,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;

    if !config.security_headers_enabled {
        return response;
    }

    let headers = response.headers_mut();
    for (name, value) in BASE_HEADERS {
        set_if_absent(headers, name, value);
    }

    set_if_absent(headers, "content-security-policy", API_CSP);

    if config.is_production() || config.hsts_enabled {
        let hsts = format!("max-age={}; includeSubDomains", config.hsts_max_age_seconds);
        if let Ok(value) = HeaderValue::from_str(&hsts) {
            set_if_absent_value(headers, "strict-transport-security", value);
        }
    }

    headers.remove("server");
    response
}

fn set_if_absent(headers: &mut http::HeaderMap, name: &'static str, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        set_if_absent_value(headers, name, value);
    }
}

fn set_if_absent_value(headers: &mut http::HeaderMap, name: &'static str, value: HeaderValue) {
    let header_name = HeaderName::from_static(name);
    if !headers.contains_key(&header_name) {
        headers.insert(header_name, value);
    }
}
