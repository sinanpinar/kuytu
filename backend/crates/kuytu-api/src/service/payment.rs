//! The NOWPayments provider: signing, the hosted invoice and the authoritative re-query.
//!
//! Three rules make this provider safe:
//!
//! 1. **The signature is checked against both canonical serialisations.** NOWPayments signs the
//!    body with its keys sorted; whether the separators are compact or spaced is a detail a
//!    merchant cannot choose, so both are accepted (ADR-052).
//! 2. **A callback is not proof of payment.** The verified body is only the fallback: an invoice
//!    that was actually paid is re-read with `GET /v1/payment/{payment_id}`, and the provider's
//!    answer wins. An unpaid invoice has no payment id, so the body is what remains — and using it
//!    is what stops NOWPayments redelivering the same notification forever.
//! 3. **Nothing secret is ever logged or returned.** A provider error is reported by status class,
//!    never with the response body, which can echo request data.

use hmac::{KeyInit, Mac};
use kuytu_core::error::ApiError;
use serde_json::Value;

/// The canonical state names the rest of the API uses.
pub const STATE_PENDING: &str = "pending";
/// See [`STATE_PENDING`].
pub const STATE_PROCESSING: &str = "processing";
/// See [`STATE_PENDING`].
pub const STATE_PARTIAL: &str = "partial";
/// See [`STATE_PENDING`].
pub const STATE_PAID: &str = "paid";
/// See [`STATE_PENDING`].
pub const STATE_OVERPAID: &str = "overpaid";
/// See [`STATE_PENDING`].
pub const STATE_FAILED: &str = "failed";
/// See [`STATE_PENDING`].
pub const STATE_REFUNDED: &str = "refunded";
/// See [`STATE_PENDING`].
pub const STATE_EXPIRED: &str = "expired";

/// The header NOWPayments signs with.
pub const SIGNATURE_HEADER: &str = "x-nowpayments-sig";

/// The provider's own status names, mapped onto the canonical ones.
fn canonical_state(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "waiting" => STATE_PENDING,
        "confirming" | "confirmed" | "sending" => STATE_PROCESSING,
        "partially_paid" => STATE_PARTIAL,
        "finished" => STATE_PAID,
        "failed" => STATE_FAILED,
        "refunded" => STATE_REFUNDED,
        "expired" => STATE_EXPIRED,
        _ => STATE_PENDING,
    }
}

/// Write one JSON value the way Python's `json.dumps(sort_keys=True)` does.
///
/// `spaced` selects the default `", "`/`": "` separators; otherwise the compact ones. Both forms
/// are in circulation, which is why verification tries each.
fn write_canonical(value: &Value, spaced: bool, out: &mut String) {
    let (item_sep, key_sep) = if spaced { (", ", ": ") } else { (",", ":") };
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_unstable();
            out.push('{');
            for (index, key) in keys.iter().enumerate() {
                if index > 0 {
                    out.push_str(item_sep);
                }
                out.push_str(&serde_json::to_string(key).unwrap_or_else(|_| "\"\"".to_owned()));
                out.push_str(key_sep);
                write_canonical(&map[*key], spaced, out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(item_sep);
                }
                write_canonical(item, spaced, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// The canonical bytes of one payload.
fn canonical_bytes(payload: &Value, spaced: bool) -> Vec<u8> {
    let mut out = String::new();
    write_canonical(payload, spaced, &mut out);
    out.into_bytes()
}

/// The hex HMAC-SHA512 NOWPayments puts in `x-nowpayments-sig`.
pub fn sign(payload: &Value, secret: &str) -> String {
    let mut mac = hmac::Hmac::<sha2::Sha512>::new_from_slice(secret.as_bytes())
        .expect("HMAC accepts any key length");
    mac.update(&canonical_bytes(payload, false));
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Constant-time check against both canonical forms.
pub fn verify(payload: Option<&Value>, signature: &str, secret: &str) -> bool {
    let Some(payload) = payload else {
        return false;
    };
    if signature.trim().is_empty() || secret.is_empty() {
        return false;
    }
    let provided = signature.trim().to_ascii_lowercase();
    for spaced in [false, true] {
        let mut mac = hmac::Hmac::<sha2::Sha512>::new_from_slice(secret.as_bytes())
            .expect("HMAC accepts any key length");
        mac.update(&canonical_bytes(payload, spaced));
        let expected: String = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if constant_time_eq(&expected, &provided) {
            if spaced {
                tracing::info!("NOWPayments IPN signature matched the spaced serialisation");
            }
            return true;
        }
    }
    tracing::warn!(
        "NOWPayments IPN signature did not match either canonical serialisation; \
         check the saved IPN secret"
    );
    false
}

/// Compare two hex digests without leaking where they differ.
fn constant_time_eq(left: &str, right: &str) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.bytes()
        .zip(right.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

/// The canonical state of one callback body, including an overpayment.
pub fn state_of(payload: &Value) -> &'static str {
    let raw = payload
        .get("payment_status")
        .and_then(Value::as_str)
        .unwrap_or("");
    let canonical = canonical_state(raw);
    if canonical != STATE_PAID {
        return canonical;
    }
    let paid = payload.get("actually_paid").and_then(Value::as_f64);
    let expected = payload.get("pay_amount").and_then(Value::as_f64);
    match (paid, expected) {
        (Some(paid), Some(expected)) if expected > 0.0 && paid > expected => STATE_OVERPAID,
        _ => STATE_PAID,
    }
}

/// A configured NOWPayments client.
pub struct Client {
    base_url: String,
    api_key: String,
    ipn_callback_url: String,
    site_url: String,
    timeout_seconds: u64,
    http: reqwest::Client,
}

impl Client {
    /// Build a client from the integration's merged values; a missing key is a 422 the admin must
    /// fix, never a silent no-op.
    pub fn new(
        values: &std::collections::HashMap<String, String>,
        site_url: &str,
    ) -> Result<Self, ApiError> {
        let read = |key: &str| values.get(key).cloned().unwrap_or_default();
        let base_url = read("base_url").trim().trim_end_matches('/').to_owned();
        let api_key = read("api_key").trim().to_owned();
        if base_url.is_empty() || api_key.is_empty() {
            // Deliberately names only the fields: never echo a value.
            return Err(ApiError::validation(
                "The NOWPayments payment provider is not configured",
            ));
        }
        let timeout_seconds = read("request_timeout_seconds")
            .trim()
            .parse::<u64>()
            .unwrap_or(15)
            .clamp(1, 120);
        Ok(Self {
            base_url,
            api_key,
            ipn_callback_url: read("ipn_callback_url").trim().to_owned(),
            site_url: site_url.trim_end_matches('/').to_owned(),
            timeout_seconds,
            http: reqwest::Client::new(),
        })
    }

    /// One API call. Never surfaces the provider's body on failure: it may echo a key hint.
    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&Value>,
        allow_missing: bool,
    ) -> Result<Option<Value>, ApiError> {
        let url = format!("{}{path}", self.base_url);
        let mut request = self
            .http
            .request(method, &url)
            .header("x-api-key", &self.api_key)
            .header("Accept", "application/json")
            .timeout(std::time::Duration::from_secs(self.timeout_seconds));
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = match request.send().await {
            Ok(response) => response,
            Err(error) => {
                tracing::warn!(error = %error, "NOWPayments request failed");
                return Err(ApiError::new(
                    http::StatusCode::BAD_GATEWAY,
                    "PAYMENT_PROVIDER_UNREACHABLE",
                    "The payment provider could not be reached. No coins were charged. \
                     Please try again later.",
                ));
            }
        };
        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND && allow_missing {
            return Ok(None);
        }
        if status.is_client_error() || status.is_server_error() {
            tracing::warn!(status = status.as_u16(), "NOWPayments answered an error");
            return Err(error_for_status(status));
        }
        let data: Value = match response.json().await {
            Ok(data @ Value::Object(_)) => data,
            _ => {
                return Err(ApiError::new(
                    http::StatusCode::BAD_GATEWAY,
                    "PAYMENT_PROVIDER_BAD_RESPONSE",
                    "The payment provider returned an answer we cannot read. No coins were \
                     charged. Please try again later.",
                ));
            }
        };
        Ok(Some(data))
    }

    /// Mint one hosted invoice and return `(invoice_id, checkout_url)`.
    pub async fn create_invoice(
        &self,
        order_id: i64,
        amount: &str,
        currency: &str,
        order_type: &str,
    ) -> Result<(String, String), ApiError> {
        let mut payload = serde_json::json!({
            "price_amount": amount,
            "price_currency": currency.to_ascii_lowercase(),
            "order_id": order_id.to_string(),
            "order_description": format!("{order_type} order #{order_id}"),
            "success_url": format!("{}/checkout/result?order_id={order_id}", self.site_url),
            "cancel_url": format!("{}/orders/{order_id}", self.site_url),
        });
        if !self.ipn_callback_url.is_empty()
            && let Some(object) = payload.as_object_mut()
        {
            object.insert(
                "ipn_callback_url".to_owned(),
                Value::String(self.ipn_callback_url.clone()),
            );
        }
        let data = self
            .request(reqwest::Method::POST, "/v1/invoice", Some(&payload), false)
            .await?
            .ok_or_else(|| ApiError::internal("invoice request answered nothing"))?;
        let invoice_id = data
            .get("id")
            .map(|value| value.to_string().trim_matches('"').to_owned())
            .unwrap_or_default();
        let checkout_url = data
            .get("invoice_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if invoice_id.is_empty() || checkout_url.is_empty() {
            return Err(ApiError::new(
                http::StatusCode::BAD_GATEWAY,
                "PAYMENT_PROVIDER_BAD_RESPONSE",
                "The payment provider did not return a checkout link. No coins were charged. \
                 Please try again later.",
            ));
        }
        Ok((invoice_id, checkout_url))
    }

    /// The authoritative state of one payment; `None` when the provider does not know it.
    pub async fn payment_state(&self, payment_id: &str) -> Result<Option<&'static str>, ApiError> {
        let path = format!("/v1/payment/{}", urlencode(payment_id));
        let data = self
            .request(reqwest::Method::GET, &path, None, true)
            .await?;
        Ok(data.as_ref().map(|data| {
            if state_of(data) != STATE_PAID {
                return canonical_state(
                    data.get("payment_status")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                );
            }
            state_of(data)
        }))
    }
}

/// Percent-encode one path segment (ids are digits, but a caller may send anything).
fn urlencode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// The 4xx/5xx class as an error the client can act on, without the provider's body.
fn error_for_status(status: reqwest::StatusCode) -> ApiError {
    if status.is_server_error() {
        return ApiError::new(
            http::StatusCode::BAD_GATEWAY,
            "PAYMENT_PROVIDER_UNAVAILABLE",
            "The payment provider is temporarily unavailable. No coins were charged.",
        );
    }
    match status.as_u16() {
        401 | 403 => ApiError::new(
            http::StatusCode::BAD_GATEWAY,
            "PAYMENT_PROVIDER_NOT_CONFIGURED",
            "The payment provider rejected our credentials. No coins were charged.",
        ),
        429 => ApiError::new(
            http::StatusCode::BAD_GATEWAY,
            "PAYMENT_PROVIDER_RATE_LIMITED",
            "The payment provider is rate limiting us. No coins were charged. Please try again.",
        ),
        _ => ApiError::new(
            http::StatusCode::BAD_GATEWAY,
            "PAYMENT_PROVIDER_REJECTED",
            "The payment provider refused the request. No coins were charged.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_compact_form_is_python_json_sorted_keys() {
        let payload = json!({"b": 1, "a": "x", "c": [true, null]});
        assert_eq!(
            String::from_utf8(canonical_bytes(&payload, false)).unwrap(),
            r#"{"a":"x","b":1,"c":[true,null]}"#
        );
        assert_eq!(
            String::from_utf8(canonical_bytes(&payload, true)).unwrap(),
            r#"{"a": "x", "b": 1, "c": [true, null]}"#
        );
    }

    #[test]
    fn a_signature_verifies_in_both_serialisations() {
        let payload = json!({"payment_id": "1", "payment_status": "finished"});
        let secret = "s3cret";
        let compact = sign(&payload, secret);
        assert!(verify(Some(&payload), &compact, secret));
        let mut spaced = String::new();
        let mut mac = hmac::Hmac::<sha2::Sha512>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(&canonical_bytes(&payload, true));
        spaced.push_str(
            &mac.finalize()
                .into_bytes()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
        );
        assert!(verify(Some(&payload), &spaced, secret));
        assert!(!verify(Some(&payload), &"0".repeat(128), secret));
    }

    #[test]
    fn an_overpayment_is_its_own_state() {
        assert_eq!(state_of(&json!({"payment_status": "finished"})), STATE_PAID);
        assert_eq!(
            state_of(&json!({
                "payment_status": "finished",
                "actually_paid": 2.0,
                "pay_amount": 1.0
            })),
            STATE_OVERPAID
        );
        assert_eq!(
            state_of(&json!({"payment_status": "expired"})),
            STATE_EXPIRED
        );
        assert_eq!(state_of(&json!({"payment_status": "weird"})), STATE_PENDING);
    }
}
