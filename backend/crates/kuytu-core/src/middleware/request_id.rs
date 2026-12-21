//! Request correlation id.
//!
//! An incoming `X-Request-ID` is reused only when it is a short, safe token; anything else is
//! replaced by a fresh UUID. The chosen value is stored in the request extensions (so a handler
//! or an error can log it) and echoed on the response.

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;
use http::HeaderValue;
use http::header::HeaderName;

/// The header the frontend and the logs share.
pub const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

/// Maximum accepted length of an inbound request id (matches the Python pattern).
const MAX_LEN: usize = 64;

/// The correlation id chosen for the current request.
#[derive(Debug, Clone)]
pub struct RequestId(pub String);

/// Reuse a well-formed inbound id, otherwise generate one; always echo it back.
pub async fn add_request_id(mut request: Request, next: Next) -> Response {
    let incoming = request
        .headers()
        .get(&REQUEST_ID_HEADER)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let id = if is_acceptable(incoming) {
        incoming.to_owned()
    } else {
        uuid::Uuid::new_v4().to_string()
    };

    request.extensions_mut().insert(RequestId(id.clone()));
    let mut response = next.run(request).await;
    if let Ok(value) = HeaderValue::from_str(&id) {
        response.headers_mut().insert(REQUEST_ID_HEADER, value);
    }
    response
}

/// `^[A-Za-z0-9._:-]{1,64}$` without pulling a regex engine into the hot path.
fn is_acceptable(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= MAX_LEN
        && raw
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_token_is_kept() {
        assert!(is_acceptable("abc-123_DEF:4.5"));
    }

    #[test]
    fn empty_or_oversized_values_are_replaced() {
        assert!(!is_acceptable(""));
        assert!(!is_acceptable(&"a".repeat(MAX_LEN + 1)));
    }

    #[test]
    fn a_value_that_could_inject_a_header_is_replaced() {
        assert!(!is_acceptable("abc 123"));
        assert!(!is_acceptable("abc\r\nX-Evil: 1"));
        assert!(!is_acceptable("abc<123>"));
    }
}
