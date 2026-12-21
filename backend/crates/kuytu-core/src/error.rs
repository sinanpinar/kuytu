//! The stable error envelope every Kuytu response uses.
//!
//! ```json
//! {"error": {"code": "MACHINE_CODE", "message": "Human readable sentence"}}
//! ```
//!
//! A validation failure may additionally name the request field it belongs to, so a form can
//! bind the copy and the highlight to the right input:
//!
//! ```json
//! {"error": {"code": "VALIDATION_ERROR", "message": "…", "field": "base_url"}}
//! ```
//!
//! The frontend maps an unknown `code` to a generic copy entry, so a new code means a new
//! mapping there — the envelope itself must never change shape.

use axum::Json;
use axum::response::{IntoResponse, Response};
use http::StatusCode;
use http::header::{HeaderName, HeaderValue};
use serde::Serialize;

/// An application error carrying the HTTP status, the machine code and the user-facing sentence.
#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: String,
    pub message: String,
    pub field: Option<String>,
    pub headers: Vec<(HeaderName, HeaderValue)>,
}

#[derive(Serialize)]
struct Envelope<'a> {
    error: Detail<'a>,
}

#[derive(Serialize)]
struct Detail<'a> {
    code: &'a str,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<&'a str>,
}

impl ApiError {
    /// The general constructor: every other helper funnels through it.
    pub fn new(status: StatusCode, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
            field: None,
            headers: Vec::new(),
        }
    }

    /// Attach the request field a validation failure belongs to.
    pub fn with_field(mut self, field: impl Into<String>) -> Self {
        self.field = Some(field.into());
        self
    }

    /// Replace the error code while keeping the status and message.
    ///
    /// Conflict refusals in the automation layer are distinguished by their code
    /// (`REVIEW_REVISION_STALE`, `AUTOMATION_MODE_SHADOW`, …), so a rule produces the sentence and
    /// its code separately instead of re-deriving one from the other.
    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = code.into();
        self
    }

    /// Attach one response header (rate-limit information, `Retry-After`, …).
    pub fn with_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.headers.push((name, value));
        self
    }

    pub fn not_found(entity: &str) -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            format!("{entity} not found"),
        )
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", message)
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, "FORBIDDEN", message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, "CONFLICT", message)
    }

    /// A 422 whose `field` lets the form highlight the offending input.
    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            message,
        )
    }

    /// A 429 carrying the headers the frontend reads to back off.
    pub fn rate_limited(retry_after_seconds: u64, limit: Option<u64>) -> Self {
        let retry_after = HeaderValue::from_str(&retry_after_seconds.to_string())
            .unwrap_or_else(|_| HeaderValue::from_static("60"));
        let mut error = Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "RATE_LIMITED",
            "Too many requests. Please wait.",
        )
        .with_header(HeaderName::from_static("retry-after"), retry_after.clone())
        .with_header(HeaderName::from_static("x-ratelimit-reset"), retry_after);
        if let Some(limit) = limit {
            if let Ok(value) = HeaderValue::from_str(&limit.to_string()) {
                error = error
                    .with_header(HeaderName::from_static("x-ratelimit-limit"), value)
                    .with_header(
                        HeaderName::from_static("x-ratelimit-remaining"),
                        HeaderValue::from_static("0"),
                    );
            }
        }
        error
    }

    /// A 500 that logs the cause and never leaks it to the client.
    pub fn internal(cause: impl std::fmt::Display) -> Self {
        tracing::error!(error = %cause, "unhandled error");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "INTERNAL_ERROR",
            "An unexpected error occurred",
        )
    }

    fn body(&self) -> Envelope<'_> {
        Envelope {
            error: Detail {
                code: &self.code,
                message: &self.message,
                field: self.field.as_deref(),
            },
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{}: {} ({})",
            self.status, self.code, self.message
        )
    }
}

impl std::error::Error for ApiError {}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status;
        let headers = self.headers.clone();
        let body = serde_json::to_value(self.body())
            .unwrap_or_else(|_| serde_json::json!({"error": {"code": "INTERNAL_ERROR"}}));
        let mut response = (status, Json(body)).into_response();
        for (name, value) in headers {
            response.headers_mut().insert(name, value);
        }
        response
    }
}

/// The body Starlette returns for an unknown route (`{"detail":"Not Found"}`).
///
/// Kept byte-compatible on purpose: the frontend and the conformance suite compare against it.
pub fn not_found_response() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({"detail": "Not Found"})),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_envelope_has_the_documented_shape() {
        let error = ApiError::new(StatusCode::CONFLICT, "CONFLICT", "already exists");
        let json = serde_json::to_value(error.body()).expect("serializes");
        assert_eq!(
            json,
            serde_json::json!({"error": {"code": "CONFLICT", "message": "already exists"}})
        );
    }

    #[test]
    fn a_field_is_emitted_only_when_it_is_set() {
        let with_field = ApiError::validation("bad").with_field("base_url");
        let json = serde_json::to_value(with_field.body()).expect("serializes");
        assert_eq!(json["error"]["field"], "base_url");

        let without = ApiError::validation("bad");
        let json = serde_json::to_value(without.body()).expect("serializes");
        assert!(json["error"].get("field").is_none());
    }

    #[test]
    fn a_rate_limit_error_carries_its_headers() {
        let error = ApiError::rate_limited(30, Some(60));
        let names: Vec<&str> = error
            .headers
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert!(names.contains(&"retry-after"));
        assert!(names.contains(&"x-ratelimit-limit"));
        assert!(names.contains(&"x-ratelimit-remaining"));
    }

    #[test]
    fn the_helpers_use_the_codes_the_frontend_maps() {
        assert_eq!(ApiError::not_found("Story").code, "NOT_FOUND");
        assert_eq!(ApiError::unauthorized("no").code, "UNAUTHORIZED");
        assert_eq!(ApiError::forbidden("no").code, "FORBIDDEN");
        assert_eq!(ApiError::conflict("no").code, "CONFLICT");
        assert_eq!(ApiError::validation("no").code, "VALIDATION_ERROR");
        assert_eq!(
            ApiError::rate_limited(1, None).status,
            StatusCode::TOO_MANY_REQUESTS
        );
    }
}
