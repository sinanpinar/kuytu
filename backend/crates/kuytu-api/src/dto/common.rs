//! Helpers shared by the wire shapes.
//!
//! The most important one is [`iso`]: Pydantic v2 serialises a `datetime` with
//! `datetime.isoformat()`, which means `YYYY-MM-DDTHH:MM:SS` and **no fractional part when the
//! value has no microseconds**, and exactly six digits when it does. Every timestamp the Python
//! application produced is second-precision MySQL `DATETIME`, so a naive chrono default would be
//! wrong in a way that only a byte comparison catches.

use chrono::NaiveDateTime;
use serde::Serialize;
use utoipa::ToSchema;

/// The stable error envelope, documented so the frontend can see it in the schema view.
///
/// It is serialised by `kuytu_core::error::ApiError`; this struct exists only to name the shape
/// in the OpenAPI document.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorEnvelope {
    pub error: ErrorDetail,
}

/// The inner object of [`ErrorEnvelope`].
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorDetail {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

/// Serialise a naive timestamp the way Pydantic does.
pub fn iso(value: NaiveDateTime) -> String {
    let micros = value.and_utc().timestamp_subsec_micros();
    if micros == 0 {
        value.format("%Y-%m-%dT%H:%M:%S").to_string()
    } else {
        format!("{}.{micros:06}", value.format("%Y-%m-%dT%H:%M:%S"))
    }
}

/// [`iso`] for an optional timestamp.
pub fn iso_opt(value: Option<NaiveDateTime>) -> Option<String> {
    value.map(iso)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .and_then(|date| date.and_hms_opt(hour, minute, second))
            .expect("valid timestamp")
    }

    #[test]
    fn a_second_precision_timestamp_has_no_fraction() {
        assert_eq!(iso(at(2026, 11, 11, 16, 56, 42)), "2026-11-11T16:56:42");
    }

    #[test]
    fn a_timestamp_with_microseconds_keeps_six_digits() {
        let mut value = at(2026, 11, 11, 16, 56, 42);
        value += chrono::Duration::microseconds(123_000);
        assert_eq!(iso(value), "2026-11-11T16:56:42.123000");
    }

    #[test]
    fn an_optional_timestamp_stays_null() {
        assert_eq!(iso_opt(None), None);
        assert_eq!(
            iso_opt(Some(at(2026, 1, 2, 3, 4, 5))),
            Some("2026-01-02T03:04:05".to_owned())
        );
    }
}
