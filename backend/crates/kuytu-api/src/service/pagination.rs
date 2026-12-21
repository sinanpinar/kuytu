//! `skip`/`limit` validation, shared by every list endpoint (project rule §5.7).
//!
//! The bounds are admin-managed: `PAGINATION_MAX_LIMIT` is the ceiling and an endpoint may lower
//! the default with `Pagination::for_endpoint(…, Some(100))`. The messages are the ones the
//! Python dependency produces, including the Pydantic wording for a malformed query value,
//! because the frontend maps them onto fields.

use http::StatusCode;
use kuytu_core::error::ApiError;

use crate::service::settings::SettingsService;

/// Hard ceiling that keeps an absurd value from reaching MySQL even if an administrator
/// misconfigures the setting (mirrors `ABSOLUTE_MAX_LIMIT`).
pub const ABSOLUTE_MAX_LIMIT: u64 = 1000;

/// A validated pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pagination {
    pub skip: u64,
    pub limit: u64,
}

/// The raw query values, before validation.
#[derive(Debug, Default, serde::Deserialize)]
pub struct RawPagination {
    pub skip: Option<String>,
    pub limit: Option<String>,
}

fn invalid(field: &str, message: &str) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
        message,
    )
    .with_field(field)
}

impl Pagination {
    /// Validate a query pair against the configured bounds.
    pub fn from_query(
        raw: &RawPagination,
        settings: &SettingsService,
        default_limit: Option<u64>,
    ) -> Result<Self, ApiError> {
        let skip = match raw.skip.as_deref() {
            None => 0,
            Some(value) => value.trim().parse::<u64>().map_err(|_| {
                invalid(
                    "skip",
                    "Input should be a valid integer, unable to parse string as an integer",
                )
            })?,
        };

        let maximum = settings.get_int("PAGINATION_MAX_LIMIT").max(1) as u64;
        let configured_default = default_limit
            .unwrap_or_else(|| settings.get_int("PAGINATION_DEFAULT_LIMIT").max(1) as u64);
        let fallback = configured_default.clamp(1, maximum);

        let limit = match raw.limit.as_deref() {
            None => fallback,
            Some(value) => {
                let parsed = value.trim().parse::<u64>().map_err(|_| {
                    invalid(
                        "limit",
                        "Input should be a valid integer, unable to parse string as an integer",
                    )
                })?;
                if parsed < 1 {
                    return Err(invalid(
                        "limit",
                        "Input should be greater than or equal to 1",
                    ));
                }
                if parsed > ABSOLUTE_MAX_LIMIT {
                    return Err(invalid(
                        "limit",
                        "Input should be less than or equal to 1000",
                    ));
                }
                if parsed > maximum {
                    // The Python dependency raises a plain ValidationException here, so the body
                    // carries no `field` — the sentence names the bound instead.
                    return Err(ApiError::validation(format!(
                        "limit must be at most {maximum}"
                    )));
                }
                parsed
            }
        };

        Ok(Self { skip, limit })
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

    fn raw(skip: Option<&str>, limit: Option<&str>) -> RawPagination {
        RawPagination {
            skip: skip.map(str::to_owned),
            limit: limit.map(str::to_owned),
        }
    }

    #[test]
    fn an_absent_limit_uses_the_endpoint_default() {
        let settings = settings(&[
            ("PAGINATION_DEFAULT_LIMIT", "20"),
            ("PAGINATION_MAX_LIMIT", "100"),
        ]);
        let page = Pagination::from_query(&raw(None, None), &settings, Some(100)).expect("valid");
        assert_eq!(
            page,
            Pagination {
                skip: 0,
                limit: 100
            }
        );
    }

    #[test]
    fn a_limit_above_the_configured_maximum_is_rejected_with_the_python_sentence() {
        let settings = settings(&[
            ("PAGINATION_DEFAULT_LIMIT", "20"),
            ("PAGINATION_MAX_LIMIT", "100"),
        ]);
        let error = Pagination::from_query(&raw(None, Some("101")), &settings, Some(100))
            .expect_err("must be rejected");
        assert_eq!(error.message, "limit must be at most 100");
        assert_eq!(
            error.field, None,
            "the Python dependency names no field here"
        );
    }

    #[test]
    fn a_zero_limit_is_rejected() {
        let settings = settings(&[("PAGINATION_MAX_LIMIT", "100")]);
        let error = Pagination::from_query(&raw(None, Some("0")), &settings, None)
            .expect_err("must be rejected");
        assert_eq!(error.message, "Input should be greater than or equal to 1");
    }

    #[test]
    fn a_negative_skip_is_rejected() {
        let settings = settings(&[("PAGINATION_MAX_LIMIT", "100")]);
        let error = Pagination::from_query(&raw(Some("-1"), None), &settings, None)
            .expect_err("must be rejected");
        assert_eq!(error.field.as_deref(), Some("skip"));
    }

    #[test]
    fn a_non_numeric_value_names_its_field() {
        let settings = settings(&[("PAGINATION_MAX_LIMIT", "100")]);
        let error = Pagination::from_query(&raw(None, Some("abc")), &settings, None)
            .expect_err("must be rejected");
        assert_eq!(error.field.as_deref(), Some("limit"));
    }
}
