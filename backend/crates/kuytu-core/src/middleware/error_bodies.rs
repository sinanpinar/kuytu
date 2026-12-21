//! Starlette-shaped error bodies for responses axum generates itself.
//!
//! axum answers an unmatched method with `405` and the `Allow` header but an empty body, while
//! FastAPI/Starlette answers `{"detail": "Method Not Allowed"}` **and** keeps `Allow`. The
//! frontend and the conformance suite read the body, so the header is preserved and only the
//! body is replaced.

use axum::Json;
use axum::extract::Request;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http::StatusCode;
use http::header::{CONTENT_LENGTH, CONTENT_TYPE};

/// Replace the body of a framework-generated 405 with the documented JSON shape.
pub async fn normalize_error_bodies(request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    if response.status() != StatusCode::METHOD_NOT_ALLOWED {
        return response;
    }

    let (parts, _body) = response.into_parts();
    let mut normalized = (
        StatusCode::METHOD_NOT_ALLOWED,
        Json(serde_json::json!({"detail": "Method Not Allowed"})),
    )
        .into_response();

    // Keep `Allow` (and any other header the router produced), but not a stale body length.
    for (name, value) in parts.headers.iter() {
        if name == CONTENT_TYPE || name == CONTENT_LENGTH {
            continue;
        }
        normalized.headers_mut().insert(name.clone(), value.clone());
    }
    normalized
}
