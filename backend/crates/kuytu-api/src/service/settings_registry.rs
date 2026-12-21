//! The platform-settings registry: types, limits and the canonical string form.
//!
//! Ported from `app/services/app_settings.py` at the cutover. `data.rs` holds the 43 keys, groups,
//! labels, descriptions and bounds, and it is **maintained by hand** since the Python source it was
//! generated from is gone (ADR-080); a new setting is an edit there plus a migration when it needs
//! a stored value.
//!
//! The rule that matters: **everything is stored as a canonical string.** `true`/`false`, `70`,
//! `0.01`, a lower-cased address, a comma-joined code list. A reader therefore never has to guess
//! what `"True"` meant, and `test_app_settings.py` asserts that shape.

mod data;

use std::collections::HashMap;

pub use data::DEFINITIONS;

use kuytu_core::error::ApiError;

/// One registry entry.
#[derive(Debug)]
pub struct SettingDefinition {
    pub key: &'static str,
    pub group: &'static str,
    pub kind: &'static str,
    pub default: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub choices: &'static [&'static str],
    pub max_length: usize,
    pub secret: bool,
}

/// Look one key up.
pub fn definition(key: &str) -> Option<&'static SettingDefinition> {
    DEFINITIONS.iter().find(|entry| entry.key == key)
}

/// Every key with its documented default, as canonical strings.
pub fn defaults() -> HashMap<&'static str, &'static str> {
    DEFINITIONS
        .iter()
        .map(|entry| (entry.key, entry.default))
        .collect()
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::validation(message)
}

/// Validate `raw` for `definition` and return its canonical string form.
pub fn canonical(definition: &SettingDefinition, raw: &str) -> Result<String, ApiError> {
    let key = definition.key;
    match definition.kind {
        "bool" => match raw.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok("true".to_owned()),
            "false" | "0" | "no" | "off" => Ok("false".to_owned()),
            _ => Err(invalid(format!("{key} must be true or false"))),
        },
        "select" => {
            let text = raw.trim().to_ascii_lowercase();
            if definition.choices.contains(&text.as_str()) {
                Ok(text)
            } else {
                Err(invalid(format!(
                    "{key} must be one of: {}",
                    definition.choices.join(", ")
                )))
            }
        }
        "csv" => {
            let mut seen: Vec<String> = Vec::new();
            for item in raw.split(',') {
                let code = item.trim().to_ascii_lowercase();
                if code.is_empty() {
                    continue;
                }
                if !is_valid_code(&code) {
                    return Err(invalid(format!("{key} contains an invalid code: {code:?}")));
                }
                if !seen.contains(&code) {
                    seen.push(code);
                }
            }
            Ok(seen.join(","))
        }
        "int" => {
            let whole: i64 = raw
                .trim()
                .parse()
                .map_err(|_| invalid(format!("{key} must be a whole number")))?;
            if let Some(min) = definition.min {
                if (whole as f64) < min {
                    return Err(invalid(format!("{key} must be at least {}", min as i64)));
                }
            }
            if let Some(max) = definition.max {
                if (whole as f64) > max {
                    return Err(invalid(format!("{key} must be at most {}", max as i64)));
                }
            }
            Ok(whole.to_string())
        }
        "decimal" => {
            let text = raw.trim();
            let number: f64 = text
                .parse()
                .map_err(|_| invalid(format!("{key} must be a number")))?;
            if let Some(min) = definition.min {
                if number < min {
                    return Err(invalid(format!("{key} must be at least {min}")));
                }
            }
            if let Some(max) = definition.max {
                if number > max {
                    return Err(invalid(format!("{key} must be at most {max}")));
                }
            }
            Ok(trim_decimal(text))
        }
        "email" => {
            let text = raw.trim().to_ascii_lowercase();
            if !text.is_empty() && !looks_like_email(&text) {
                return Err(invalid(format!("{key} must be a valid e-mail address")));
            }
            Ok(text)
        }
        _ => {
            let text = raw.trim().to_owned();
            if key.ends_with("CURRENCY") {
                // Python uppercases *before* matching and stores the upper-case form.
                let upper = text.to_ascii_uppercase();
                if !is_currency(&upper) {
                    return Err(invalid(format!("{key} must be a 3-letter currency code")));
                }
                return Ok(upper);
            }
            if text.chars().count() > definition.max_length {
                return Err(invalid(format!(
                    "{key} must be at most {} characters",
                    definition.max_length
                )));
            }
            Ok(text)
        }
    }
}

fn is_valid_code(code: &str) -> bool {
    code.len() <= 64
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn looks_like_email(text: &str) -> bool {
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    !local.is_empty() && domain.contains('.') && !text.contains(char::is_whitespace)
}

fn is_currency(text: &str) -> bool {
    text.len() == 3 && text.bytes().all(|b| b.is_ascii_uppercase())
}

/// `format(Decimal(text).normalize(), "f")`: keep the significant digits, drop a trailing `.0`.
fn trim_decimal(text: &str) -> String {
    if !text.contains('.') {
        return text.to_owned();
    }
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// The two rules that relate one setting to another.
///
/// A single-key bound cannot express these, which is why they run against the *merged* state after
/// every change.
pub fn cross_validate(values: &HashMap<String, String>) -> Result<(), ApiError> {
    let read = |key: &str| {
        values
            .get(key)
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0)
    };

    if read("MINIMUM_TIP_COINS") > read("MAXIMUM_TIP_COINS") {
        return Err(invalid(
            "Minimum tip cannot be greater than the maximum tip",
        ));
    }
    if read("PAGINATION_DEFAULT_LIMIT") > read("PAGINATION_MAX_LIMIT") {
        return Err(invalid(
            "Default page size cannot exceed the maximum page size",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str) -> &'static SettingDefinition {
        definition(key).unwrap_or_else(|| panic!("{key} is in the registry"))
    }

    fn merged() -> HashMap<String, String> {
        defaults()
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect()
    }

    #[test]
    fn the_registry_matches_the_python_one() {
        // Generated from SETTING_DEFINITIONS (~43 entries); a change here means the generator ran
        // against a different Python source.
        assert!(!DEFINITIONS.is_empty());
        assert!(defaults().contains_key("AUTHOR_UNLOCK_SHARE_PERCENT"));
        assert_eq!(entry("AUTHOR_UNLOCK_SHARE_PERCENT").group, "monetization");
        assert_eq!(entry("EMAIL_VERIFICATION_REQUIRED").group, "email");
        // The relay left the registry in ADR-056 and must not come back.
        assert!(definition("EMAIL_BACKEND").is_none());
        assert!(definition("SMTP_HOST").is_none());
        assert!(definition("SMTP_PASSWORD").is_none());
    }

    #[test]
    fn a_boolean_is_stored_as_the_lowercase_word() {
        let definition = entry("EMAIL_VERIFICATION_REQUIRED");
        assert_eq!(canonical(definition, "TRUE").expect("valid"), "true");
        assert_eq!(canonical(definition, "0").expect("valid"), "false");
        assert!(canonical(definition, "maybe").is_err());
    }

    #[test]
    fn an_integer_respects_its_bounds() {
        let definition = entry("AUTHOR_UNLOCK_SHARE_PERCENT");
        assert_eq!(canonical(definition, " 70 ").expect("valid"), "70");
        assert!(canonical(definition, "120").is_err());
        assert!(canonical(definition, "-1").is_err());
        assert!(canonical(definition, "seventy").is_err());
    }

    #[test]
    fn a_decimal_loses_its_trailing_zeros() {
        assert_eq!(
            canonical(entry("COIN_UNIT_PRICE"), "0.010").expect("valid"),
            "0.01"
        );
    }

    #[test]
    fn a_currency_is_three_upper_case_letters() {
        let definition = entry("DEFAULT_CURRENCY");
        assert_eq!(canonical(definition, "try").expect("valid"), "TRY");
        assert!(canonical(definition, "TR").is_err());
    }

    #[test]
    fn the_tip_and_page_bounds_are_related() {
        let mut values = merged();
        assert!(cross_validate(&values).is_ok());

        values.insert("MINIMUM_TIP_COINS".to_owned(), "50".to_owned());
        values.insert("MAXIMUM_TIP_COINS".to_owned(), "10".to_owned());
        assert_eq!(
            cross_validate(&values).expect_err("refused").message,
            "Minimum tip cannot be greater than the maximum tip"
        );

        let mut values = merged();
        values.insert("PAGINATION_DEFAULT_LIMIT".to_owned(), "500".to_owned());
        values.insert("PAGINATION_MAX_LIMIT".to_owned(), "100".to_owned());
        assert_eq!(
            cross_validate(&values).expect_err("refused").message,
            "Default page size cannot exceed the maximum page size"
        );
    }

    #[test]
    fn every_default_is_already_canonical() {
        for definition in DEFINITIONS {
            assert_eq!(
                canonical(definition, definition.default).expect(definition.key),
                definition.default,
                "{} default is not canonical",
                definition.key
            );
        }
    }
}
