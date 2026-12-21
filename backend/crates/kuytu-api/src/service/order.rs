//! Orders, payment providers and provider webhooks.
//!
//! Three rules carry the money:
//!
//! 1. **A checkout is idempotent.** A retried `POST /orders` returns the order it already created;
//!    the unique `idempotency_key` column is the guarantee, not a lookup that could race.
//! 2. **A webhook credits exactly once.** `webhook_events` is unique on `(provider, event_id)`, so a
//!    replayed callback is acknowledged and reported as `duplicate` instead of moving coins again.
//! 3. **A signature is checked before anything else.** An unsigned or mis-signed body answers 401 and
//!    never touches an order — the proof comes before the effect.
//!
//! The mock provider is the development stand-in: it advertises a hosted checkout URL, signs with the
//! shared `WEBHOOK_SECRET`, and is only reachable while `MOCK_PAYMENTS_ENABLED` is on.

use hmac::{Hmac, KeyInit, Mac};
use kuytu_core::config::Config;
use kuytu_core::error::ApiError;
use sha2::Sha256;
use sqlx::MySqlPool;

use crate::dto::money::{OrderCheckoutDto, OrderCreate, OrderDto, PaymentProviderDto, WebhookDto};
use crate::repo::monetization as money_repo;
use crate::repo::wallet::{Applied, LedgerEntry};
use crate::service::settings::SettingsService;
use crate::service::validation;
use crate::service::wallet::TX_PURCHASE;

/// The provider name the mock uses.
pub const MOCK: &str = "mock";
/// The crypto provider. Checkouts are minted by the real API in W6c; the webhook path exists now so
/// a stored key can be verified the moment a payment lands.
pub const NOWPAYMENTS: &str = "nowpayments";

/// The two `orders.order_type` values the `ck_orders_type` CHECK allows.
pub const ORDER_TYPES: [&str; 2] = ["coin_purchase", "subscription"];

/// Every `?payment_flag=` value, with the predicate behind it (ADR-111).
///
/// The flag is **derived** — `orders` has no such column and never did. Four values come from what
/// the webhook already writes: the provider's canonical state lands on `provider_status`
/// (`partial` for an underpayment, `overpaid` for a surplus), and the two settlement columns say
/// whether a human or a refund is owed. `late` is the one fact that had to be recorded when it
/// happened, because the transition overwrites the state it comes from
/// (`orders.late_payment`, migration `0004`).
///
/// Keeping the mapping here — one predicate per flag, next to the schema it reads — is what stops
/// the filter and the badges an operator sees from drifting apart (project rule §8b).
pub const PAYMENT_FLAGS: [(&str, &str); 5] = [
    ("underpaid", "provider_status = 'partial'"),
    ("overpaid", "provider_status = 'overpaid'"),
    ("late", "late_payment = 1"),
    ("review", "requires_review = 1"),
    ("manual_refund", "manual_refund_required = 1"),
];

/// The SQL predicate for one `payment_flag`, or `None` when the value is not a filter.
///
/// The predicate is a `&'static str` from [`PAYMENT_FLAGS`], so it is interpolated by the repository
/// and the caller's text never reaches the query.
pub fn payment_flag_predicate(flag: &str) -> Option<&'static str> {
    PAYMENT_FLAGS
        .iter()
        .find(|(value, _)| *value == flag)
        .map(|(_, predicate)| *predicate)
}

/// A cleared `<select>` submits its empty option, so `?payment_flag=` means "no filter" rather than
/// "the empty flag". Every optional string filter is normalised the same way.
fn optional_filter(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// The hex HMAC-SHA256 of a raw body, which is what `X-Webhook-Signature` carries.
pub fn sign(secret: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac accepts any key");
    mac.update(body);
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Constant-time signature check: a wrong length is a failure, never a panic.
pub fn verify_signature(secret: &str, body: &[u8], signature: &str) -> bool {
    let expected = sign(secret, body);
    if expected.len() != signature.len() {
        return false;
    }
    expected
        .bytes()
        .zip(signature.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

/// The providers this build can advertise.
///
/// `mock` is a development stand-in and never appears in production. `nowpayments` appears exactly
/// when its integration is enabled **and** configured: advertising a provider whose key is missing
/// would hand a reader a checkout that can only fail (ADR-038).
pub async fn available_providers(pool: &MySqlPool, config: &Config) -> Vec<PaymentProviderDto> {
    let mut providers = Vec::new();
    if config.mock_payments_enabled && !config.is_production() {
        providers.push(PaymentProviderDto {
            name: MOCK.to_owned(),
            display_name: "Mock (development)".to_owned(),
            is_crypto: false,
            supports_refunds: true,
            available: true,
        });
    }
    if nowpayments_values(pool, config).await.is_some() {
        providers.push(PaymentProviderDto {
            name: NOWPAYMENTS.to_owned(),
            display_name: "Bitcoin / crypto".to_owned(),
            is_crypto: true,
            supports_refunds: false,
            available: true,
        });
    }
    providers
}

/// The crypto integration's merged values, but only when it is enabled and configured.
async fn nowpayments_values(
    pool: &MySqlPool,
    config: &Config,
) -> Option<std::collections::HashMap<String, String>> {
    let values = crate::service::integration_settings::values(pool, config, NOWPAYMENTS)
        .await
        .ok()?;
    let enabled = values
        .get("enabled")
        .is_some_and(|value| value.eq_ignore_ascii_case("true"));
    let configured = values
        .get("api_key")
        .is_some_and(|value| !value.trim().is_empty())
        && values
            .get("base_url")
            .is_some_and(|value| !value.trim().is_empty());
    (enabled && configured).then_some(values)
}

/// Resolve a provider name for a new order.
async fn resolve_provider(
    pool: &MySqlPool,
    config: &Config,
    requested: Option<&str>,
) -> Result<&'static str, ApiError> {
    let enabled = available_providers(pool, config).await;
    let name = requested.unwrap_or(MOCK);
    if enabled.iter().any(|provider| provider.name == name) {
        return Ok(if name == MOCK { MOCK } else { NOWPAYMENTS });
    }
    // An unknown name is a 404 (there is no such provider); a known but disabled one is a 422
    // naming the field, because the caller can fix that by choosing another provider.
    if name != MOCK && name != NOWPAYMENTS {
        return Err(ApiError::not_found("Payment provider"));
    }
    Err(
        ApiError::validation(format!("Payment provider '{name}' is not enabled"))
            .with_field("provider"),
    )
}

/// Create a coin-purchase order and return its checkout URL.
///
/// A `subscription` order is refused with a validation sentence: plans are charged from the coin
/// balance, so there is no fiat price for a provider to collect.
pub async fn create_order(
    pool: &MySqlPool,
    settings: &SettingsService,
    config: &Config,
    user_id: i64,
    body: &OrderCreate,
) -> Result<OrderCheckoutDto, ApiError> {
    if body.order_type != "coin_purchase" {
        return Err(ApiError::validation(
            "Subscriptions are bought with coins; use POST /subscriptions",
        )
        .with_field("order_type"));
    }
    let provider = resolve_provider(pool, config, body.provider.as_deref()).await?;

    let coins = body.coins.unwrap_or(0);
    if coins < 1 {
        return Err(
            ApiError::validation("A coin order requires the 'coins' field").with_field("coins"),
        );
    }
    let maximum = settings.get_int("MAXIMUM_COIN_PURCHASE").clamp(1, 100_000);
    if coins > maximum {
        return Err(ApiError::validation(format!(
            "At most {maximum} coins can be purchased at once"
        ))
        .with_field("coins"));
    }
    let unit_price = settings
        .get_str("COIN_UNIT_PRICE")
        .trim()
        .parse::<f64>()
        .unwrap_or(0.0)
        .max(0.0);
    // Two decimals, rounded half-up, exactly like the Python `Decimal` quantize.
    let amount = format!("{:.2}", (coins as f64 * unit_price * 100.0).round() / 100.0);
    if amount.parse::<f64>().unwrap_or(0.0) <= 0.0 {
        return Err(ApiError::validation(
            "The order amount must be greater than zero",
        ));
    }
    // A crypto checkout settles in the platform's payment currency (USD by default): the provider
    // charges in fiat and the payer picks the coin on its own page, so a per-order currency would
    // change nothing but the price the reader is quoted.
    let currency = if provider == NOWPAYMENTS {
        settings.get_str("PAYMENT_CURRENCY").to_uppercase()
    } else {
        match body.currency.as_deref() {
            Some(value)
                if value.chars().count() == 3 && value.chars().all(|c| c.is_ascii_uppercase()) =>
            {
                value.to_owned()
            }
            Some(_) => {
                return Err(
                    ApiError::validation("String should match pattern '^[A-Z]{3}$'")
                        .with_field("currency"),
                );
            }
            None => {
                let default = settings.get_str("DEFAULT_CURRENCY");
                if default.is_empty() {
                    "TRY".to_owned()
                } else {
                    default.to_uppercase()
                }
            }
        }
    };

    let key = format!("order:{user_id}:{}", body.idempotency_key);
    if body.idempotency_key.chars().count() < 8 {
        return Err(
            ApiError::validation("String should have at least 8 characters")
                .with_field("idempotency_key"),
        );
    }

    // A retried request must not mint a second checkout.
    if let Some(existing) = money_repo::order_by_idempotency_key(pool, &key)
        .await
        .map_err(ApiError::internal)?
    {
        return Ok(OrderCheckoutDto {
            checkout_url: existing.checkout_url.clone().unwrap_or_default(),
            order: OrderDto::from_row(&existing),
        });
    }

    let order = money_repo::create_order(
        pool,
        user_id,
        "coin_purchase",
        &amount,
        &currency,
        Some(coins),
        None,
        provider,
        &key,
    )
    .await
    .map_err(ApiError::internal)?;

    // `mock` has no external page: the checkout URL is its own callback endpoint, which is what
    // lets the suite (and a developer) drive a full payment locally. The crypto provider mints a
    // hosted invoice and we store the invoice id it returns — the payment id only exists once a
    // payer starts, so an invoice can never be fetched back (proved against the live account).
    let (checkout_url, provider_order_id) = if provider == NOWPAYMENTS {
        let values = nowpayments_values(pool, config).await.ok_or_else(|| {
            ApiError::validation("The NOWPayments payment provider is not configured")
                .with_field("provider")
        })?;
        let client = crate::service::payment::Client::new(&values, &config.site_url)?;
        let (invoice_id, url) = client
            .create_invoice(order.id, &order.amount, &order.currency, &order.order_type)
            .await?;
        (url, invoice_id)
    } else {
        (
            format!(
                "{}/api/v1/webhooks/{MOCK}?order_id={}",
                config.site_url.trim_end_matches('/'),
                order.id
            ),
            order.id.to_string(),
        )
    };
    let pending = money_repo::set_checkout(pool, order.id, &checkout_url, Some(&provider_order_id))
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Order"))?;

    Ok(OrderCheckoutDto {
        order: OrderDto::from_row(&pending),
        checkout_url,
    })
}

/// One of the caller's own orders. Somebody else's id is a 404, never a 403.
pub async fn get_order(
    pool: &MySqlPool,
    user_id: i64,
    order_id: i64,
) -> Result<OrderDto, ApiError> {
    let order = money_repo::order(pool, order_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.user_id == user_id)
        .ok_or_else(|| ApiError::not_found("Order"))?;
    Ok(OrderDto::from_row(&order))
}

/// The caller's order history.
pub async fn my_orders(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> Result<Vec<OrderDto>, ApiError> {
    let rows = money_repo::orders_for_user(pool, user_id, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows.iter().map(OrderDto::from_row).collect())
}

/// The admin order list, and how many the same filters match (ADR-115).
///
/// `payment_flag` and `order_type` are validated here, not in the router: an unknown value is a
/// `422` naming its field (`VALIDATION_ERROR`), which is the envelope the frontend binds to the
/// input. Before ADR-111 both were declared in the contract and then dropped on the floor, so every
/// value answered the unfiltered list with a `200` — a filter an operator trusts and that does
/// nothing is worse than no filter.
///
/// The total is a second `COUNT(*)` over the identical `WHERE`, so a filtered page can say
/// "1–50 of N" instead of guessing from a full page.
#[allow(clippy::too_many_arguments)]
pub async fn all_orders(
    pool: &MySqlPool,
    user_id: Option<i64>,
    status: Option<&str>,
    order_type: Option<&str>,
    payment_flag: Option<&str>,
    skip: u64,
    limit: u64,
    order: &'static str,
) -> Result<(Vec<OrderDto>, i64), ApiError> {
    let order_type = optional_filter(order_type);
    if let Some(value) = order_type
        && !ORDER_TYPES.contains(&value)
    {
        return Err(
            ApiError::validation("Input should be 'coin_purchase' or 'subscription'")
                .with_field("order_type"),
        );
    }

    // `status` stays permissive on purpose: the contract documents a free-text status filter that a
    // value outside the vocabulary simply answers with an empty page. Only the derived flag is a
    // closed set, because a typo there would return "no problems" instead of the problems.
    let predicate = match optional_filter(payment_flag) {
        None => None,
        Some(value) => Some(payment_flag_predicate(value).ok_or_else(|| {
            ApiError::validation(
                "Input should be 'underpaid', 'overpaid', 'late', 'review' or 'manual_refund'",
            )
            .with_field("payment_flag")
        })?),
    };

    let filters = money_repo::OrderFilters {
        user_id,
        status,
        order_type,
        payment_flag: predicate,
    };
    let rows = money_repo::orders(pool, &filters, skip, limit, order)
        .await
        .map_err(ApiError::internal)?;
    let total = money_repo::orders_total(pool, &filters)
        .await
        .map_err(ApiError::internal)?;
    let items: Vec<OrderDto> = rows.iter().map(OrderDto::from_row).collect();
    Ok((items, total))
}

/// The longest note `orders.payment_note` can hold (`varchar(500)`).
const MAX_DECISION_NOTE: usize = 500;

/// The sentence stored when an operator decided without writing anything.
const APPROVE_NOTE: &str = "Approved manually by an admin.";
const REJECT_NOTE: &str = "Rejected manually by an admin.";

/// Sanitize an operator's decision note and bound it to the column it is stored in.
///
/// Runs **before** any state change: a refused note must leave the order exactly as it was.
fn decision_note(note: Option<&str>) -> Result<Option<String>, ApiError> {
    let Some(raw) = note else { return Ok(None) };
    let cleaned = validation::sanitize_multiline(raw)
        .map_err(|message| ApiError::validation(message).with_field("note"))?;
    if cleaned.is_empty() {
        return Ok(None);
    }
    if cleaned.chars().count() > MAX_DECISION_NOTE {
        return Err(ApiError::validation(format!(
            "note must be at most {MAX_DECISION_NOTE} characters"
        ))
        .with_field("note"));
    }
    Ok(Some(cleaned))
}

/// Approve an order an operator reviewed by hand (late or underpaid payments).
///
/// `note` is the operator's reason, if they gave one. It is stored on the order (`payment_note`) and
/// in the audit entry, so an override is explainable later even if the order's field is overwritten.
pub async fn approve_order(
    pool: &MySqlPool,
    actor_id: i64,
    order_id: i64,
    note: Option<&str>,
) -> Result<OrderDto, ApiError> {
    let note = decision_note(note)?;
    let order = money_repo::order(pool, order_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Order"))?;
    match order.status.as_str() {
        "paid" => {
            return Err(ApiError::new(
                http::StatusCode::CONFLICT,
                "ORDER_ALREADY_PAID",
                "The order is already paid",
            ));
        }
        "refunded" => {
            return Err(ApiError::new(
                http::StatusCode::CONFLICT,
                "ORDER_ALREADY_REFUNDED",
                "A refunded order cannot be approved",
            ));
        }
        "created" => {
            return Err(ApiError::new(
                http::StatusCode::CONFLICT,
                "ORDER_NO_CHECKOUT",
                "The order has no checkout yet",
            ));
        }
        _ => {}
    }

    let paid = money_repo::mark_paid(
        pool,
        order_id,
        None,
        order.provider_status.as_deref(),
        Some(note.as_deref().unwrap_or(APPROVE_NOTE)),
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Order"))?;
    fulfil(pool, &paid).await?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "order_manual_approve",
        "order",
        order_id,
        &serde_json::json!({
            "previous_status": order.status,
            "provider_status": order.provider_status,
            "note": note,
        }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(OrderDto::from_row(&paid))
}

/// Refuse an order a reviewer rejected; received money is flagged for a manual refund.
///
/// `note` works exactly as in [`approve_order`]: sanitized, bounded, stored on the order and in the
/// audit entry.
pub async fn reject_order(
    pool: &MySqlPool,
    actor_id: i64,
    order_id: i64,
    note: Option<&str>,
) -> Result<OrderDto, ApiError> {
    let note = decision_note(note)?;
    let order = money_repo::order(pool, order_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Order"))?;
    if order.status == "paid" {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "ORDER_NOT_REJECTABLE",
            "A paid order cannot be rejected; refund it instead",
        ));
    }
    if order.status == "refunded" {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "ORDER_ALREADY_REFUNDED",
            "The order was already refunded",
        ));
    }

    let received = order
        .paid_amount
        .as_deref()
        .and_then(|value| value.parse::<f64>().ok())
        .map(|value| value > 0.0)
        .unwrap_or(false);
    let rejected = money_repo::mark_failed(
        pool,
        order_id,
        received,
        Some(note.as_deref().unwrap_or(REJECT_NOTE)),
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Order"))?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "order_manual_reject",
        "order",
        order_id,
        &serde_json::json!({
            "previous_status": order.status,
            "received_money": received,
            "note": note,
        }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(OrderDto::from_row(&rejected))
}

/// Refund a paid order: the delivered value is reversed and the money is sent back manually.
///
/// Crypto payments are irreversible, so the refund is a bookkeeping act plus an operator note — the
/// order carries `manual_refund_required` so the money does not quietly stay with the platform.
pub async fn refund_order(
    pool: &MySqlPool,
    actor_id: i64,
    order_id: i64,
) -> Result<OrderDto, ApiError> {
    let order = money_repo::order(pool, order_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Order"))?;
    if order.status != "paid" {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "ORDER_NOT_PAID",
            "Only paid orders can be refunded",
        ));
    }

    if let Some(coins) = order.coins.filter(|value| *value > 0) {
        let result = crate::repo::wallet::apply(
            pool,
            &LedgerEntry {
                user_id: order.user_id,
                amount: -coins,
                kind: crate::service::wallet::TX_REFUND,
                idempotency_key: &format!("order_refund:{order_id}"),
                reference_type: Some("order"),
                reference_id: Some(order_id),
            },
        )
        .await
        .map_err(ApiError::internal)?;
        if let Err(short) = result {
            // The coins were already spent: the reversal cannot be a debit, so the refund stays a
            // manual money transfer and the order says so.
            tracing::warn!(
                order_id,
                available = short.available,
                required = short.required,
                "refund could not debit the spent coins; the money refund stays manual"
            );
        }
    }

    let refunded = money_repo::mark_refunded(
        pool,
        order_id,
        Some("Refunded by an admin; the payment is returned manually."),
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Order"))?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "order_refund",
        "order",
        order_id,
        &serde_json::json!({ "amount": order.amount, "currency": order.currency }),
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::notification::create(
        pool,
        order.user_id,
        "order_refunded",
        None,
        None,
        &serde_json::json!({ "order_id": order_id, "amount": order.amount }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(OrderDto::from_row(&refunded))
}

/// Deliver what a paid order bought.
async fn fulfil(pool: &MySqlPool, order: &crate::model::money::OrderRow) -> Result<(), ApiError> {
    let coins = order.coins.unwrap_or(0);
    if coins <= 0 {
        return Err(ApiError::validation(
            "The coin order is missing its coin amount",
        ));
    }
    let result = crate::repo::wallet::apply(
        pool,
        &LedgerEntry {
            user_id: order.user_id,
            amount: coins,
            kind: TX_PURCHASE,
            idempotency_key: &format!("order:{}", order.id),
            reference_type: Some("order"),
            reference_id: Some(order.id),
        },
    )
    .await
    .map_err(ApiError::internal)?;
    match result {
        Ok(Applied::Created(_)) | Ok(Applied::Replayed(_)) => {}
        Err(_) => {
            return Err(ApiError::internal(
                "a credit cannot produce a negative balance",
            ));
        }
    }
    crate::repo::notification::create(
        pool,
        order.user_id,
        "coins_purchased",
        None,
        None,
        &serde_json::json!({ "order_id": order.id, "coins": coins }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(())
}

/// Handle one provider callback.
///
/// The order of the checks is the contract: signature, then event reservation, then the effect. A
/// body that is not signed by the shared secret answers 401 and leaves every order untouched; a
/// replayed event is acknowledged with `duplicate: true` and credits nothing.
pub async fn handle_webhook(
    pool: &MySqlPool,
    config: &Config,
    provider: &str,
    signature: Option<&str>,
    body: &[u8],
) -> Result<WebhookDto, ApiError> {
    if provider == NOWPAYMENTS {
        return handle_nowpayments_webhook(pool, config, signature, body).await;
    }
    if provider != MOCK {
        // An unknown path is the documented 404 rather than a silent acceptance.
        return Err(ApiError::not_found("Webhook"));
    }

    let secret = config.webhook_secret.trim();
    if secret.is_empty() {
        return Err(ApiError::internal(
            "WEBHOOK_SECRET is not configured, so no callback can be verified",
        ));
    }
    let signature = signature.unwrap_or("");
    if !verify_signature(secret, body, signature) {
        return Err(ApiError::unauthorized("Invalid webhook signature"));
    }

    let payload: serde_json::Value = serde_json::from_slice(body)
        .map_err(|error| ApiError::validation(format!("Invalid JSON body: {error}")))?;
    let event_id = payload
        .get("id")
        .and_then(|value| value.as_str())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::validation("The event has no id").with_field("id"))?;
    let event_type = payload.get("type").and_then(|value| value.as_str());

    let claimed =
        money_repo::claim_event(pool, provider, event_id, event_type, &payload.to_string())
            .await
            .map_err(ApiError::internal)?;
    if !claimed {
        return Ok(WebhookDto {
            received: true,
            provider: provider.to_owned(),
            event_id: event_id.to_owned(),
            event_type: event_type.map(str::to_owned),
            status: "duplicate".to_owned(),
            duplicate: true,
            order_id: None,
        });
    }

    let outcome = apply_event(pool, event_type, &payload).await;
    match outcome {
        Ok(order_id) => {
            money_repo::finish_event(pool, provider, event_id, "processed", None)
                .await
                .map_err(ApiError::internal)?;
            Ok(WebhookDto {
                received: true,
                provider: provider.to_owned(),
                event_id: event_id.to_owned(),
                event_type: event_type.map(str::to_owned),
                status: "processed".to_owned(),
                duplicate: false,
                order_id,
            })
        }
        Err(error) => {
            // The event stays recorded as failed, so a retry with the same id is not silently
            // treated as processed.
            money_repo::finish_event(pool, provider, event_id, "failed", Some(&error.message))
                .await
                .map_err(ApiError::internal)?;
            Err(error)
        }
    }
}

/// Apply one verified event and return the order it touched.
async fn apply_event(
    pool: &MySqlPool,
    event_type: Option<&str>,
    payload: &serde_json::Value,
) -> Result<Option<i64>, ApiError> {
    let order_id = payload
        .get("data")
        .and_then(|data| data.get("order_id"))
        .and_then(|value| value.as_i64());
    let Some(order_id) = order_id else {
        // An event without an order is not an error the caller can fix; record it and move on.
        return Ok(None);
    };
    let payment_id = payload
        .get("data")
        .and_then(|data| data.get("payment_id"))
        .and_then(|value| value.as_str());

    match event_type {
        Some("payment.succeeded") => {
            let order = money_repo::order(pool, order_id)
                .await
                .map_err(ApiError::internal)?
                .ok_or_else(|| ApiError::not_found("Order"))?;
            if order.status == "paid" {
                return Ok(Some(order_id));
            }
            let paid = money_repo::mark_paid(pool, order_id, payment_id, Some("paid"), None)
                .await
                .map_err(ApiError::internal)?
                .ok_or_else(|| ApiError::not_found("Order"))?;
            fulfil(pool, &paid).await?;
            Ok(Some(order_id))
        }
        Some("payment.failed") => {
            money_repo::mark_failed(
                pool,
                order_id,
                false,
                Some("The provider reported a failure."),
            )
            .await
            .map_err(ApiError::internal)?;
            Ok(Some(order_id))
        }
        _ => Ok(Some(order_id)),
    }
}

/// Handle one NOWPayments IPN callback.
///
/// Signature first, then the event reservation, then the effect — the same order as the mock path.
/// The body is only trusted where it must be: an invoice that was never paid has no payment id to
/// re-query, and refusing that verified body would make the provider redeliver forever.
async fn handle_nowpayments_webhook(
    pool: &MySqlPool,
    config: &Config,
    signature: Option<&str>,
    body: &[u8],
) -> Result<WebhookDto, ApiError> {
    let values = nowpayments_values(pool, config).await;
    let secret = values
        .as_ref()
        .and_then(|values| values.get("webhook_secret"))
        .map(|value| value.trim().to_owned())
        .unwrap_or_default();
    if secret.is_empty() {
        return Err(ApiError::unauthorized("Invalid webhook signature"));
    }

    let payload: serde_json::Value = serde_json::from_slice(body)
        .map_err(|error| ApiError::validation(format!("Invalid JSON body: {error}")))?;
    if !crate::service::payment::verify(Some(&payload), signature.unwrap_or(""), &secret) {
        return Err(ApiError::unauthorized("Invalid webhook signature"));
    }

    let payment_id = payload
        .get("payment_id")
        .map(|value| value.to_string().trim_matches('"').to_owned())
        .unwrap_or_default();
    if payment_id.is_empty() {
        return Err(
            ApiError::validation("The NOWPayments webhook is missing 'payment_id'")
                .with_field("payment_id"),
        );
    }
    let raw_status = payload
        .get("payment_status")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    // One event per (payment, status): a retry of the same state is a duplicate, a later state of
    // the same payment is genuinely new.
    let event_id = format!(
        "{payment_id}:{}",
        if raw_status.is_empty() {
            "unknown"
        } else {
            raw_status.as_str()
        }
    );
    let claimed = money_repo::claim_event(
        pool,
        NOWPAYMENTS,
        &event_id,
        Some(&raw_status),
        &payload.to_string(),
    )
    .await
    .map_err(ApiError::internal)?;
    if !claimed {
        return Ok(WebhookDto {
            received: true,
            provider: NOWPAYMENTS.to_owned(),
            event_id,
            event_type: Some(raw_status),
            status: "duplicate".to_owned(),
            duplicate: true,
            order_id: None,
        });
    }

    // Resolve the order: the invoice id we minted at checkout first, the echoed `order_id` second.
    let invoice_id = payload
        .get("invoice_id")
        .map(|value| value.to_string().trim_matches('"').to_owned())
        .filter(|value| !value.is_empty());
    let mut order = match invoice_id.as_deref() {
        Some(invoice_id) => money_repo::order_by_provider_order_id(pool, NOWPAYMENTS, invoice_id)
            .await
            .map_err(ApiError::internal)?,
        None => None,
    };
    if order.is_none()
        && let Some(parsed) = payload
            .get("order_id")
            .map(|value| value.to_string().trim_matches('"').to_owned())
            .and_then(|value| value.parse::<i64>().ok())
    {
        order = money_repo::order(pool, parsed)
            .await
            .map_err(ApiError::internal)?
            .filter(|row| row.provider == NOWPAYMENTS);
    }
    let Some(order) = order else {
        // A verified event whose order no longer exists is acknowledged, not retried forever.
        money_repo::finish_event(pool, NOWPAYMENTS, &event_id, "ignored", None)
            .await
            .map_err(ApiError::internal)?;
        return Ok(WebhookDto {
            received: true,
            provider: NOWPAYMENTS.to_owned(),
            event_id,
            event_type: Some(raw_status),
            status: "ignored".to_owned(),
            duplicate: false,
            order_id: None,
        });
    };

    // The provider's answer wins; the verified body is the fallback.
    let mut state = crate::service::payment::state_of(&payload);
    if let Some(values) = values.as_ref()
        && let Ok(client) = crate::service::payment::Client::new(values, &config.site_url)
        && let Ok(Some(authoritative)) = client.payment_state(&payment_id).await
    {
        state = authoritative;
    }

    let outcome = apply_nowpayments_state(pool, &order, state, &payment_id, &payload).await;
    match outcome {
        Ok(()) => {
            money_repo::finish_event(pool, NOWPAYMENTS, &event_id, "processed", None)
                .await
                .map_err(ApiError::internal)?;
            Ok(WebhookDto {
                received: true,
                provider: NOWPAYMENTS.to_owned(),
                event_id,
                event_type: Some(raw_status),
                status: "processed".to_owned(),
                duplicate: false,
                order_id: Some(order.id),
            })
        }
        Err(error) => {
            money_repo::finish_event(pool, NOWPAYMENTS, &event_id, "failed", Some(&error.message))
                .await
                .map_err(ApiError::internal)?;
            Err(error)
        }
    }
}

/// Apply one canonical NOWPayments state to its order.
async fn apply_nowpayments_state(
    pool: &MySqlPool,
    order: &crate::model::money::OrderRow,
    state: &str,
    payment_id: &str,
    payload: &serde_json::Value,
) -> Result<(), ApiError> {
    use crate::service::payment::{
        STATE_EXPIRED, STATE_FAILED, STATE_OVERPAID, STATE_PAID, STATE_PARTIAL, STATE_PROCESSING,
        STATE_REFUNDED,
    };
    // A refunded order is terminal: record what the provider says, deliver nothing again.
    if order.status == "refunded" {
        money_repo::set_provider_status(pool, order.id, state)
            .await
            .map_err(ApiError::internal)?;
        return Ok(());
    }
    match state {
        STATE_PAID | STATE_OVERPAID => {
            if order.status == "paid" {
                money_repo::set_provider_status(pool, order.id, state)
                    .await
                    .map_err(ApiError::internal)?;
                return Ok(());
            }
            let note = (state == STATE_OVERPAID).then(|| {
                format!(
                    "Overpaid: {} of {} {} arrived. The ordered value was delivered; the surplus \
                     needs an admin decision.",
                    payload
                        .get("actually_paid")
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "an unknown amount".to_owned()),
                    order.amount,
                    order.currency
                )
            });
            let paid = money_repo::mark_paid(
                pool,
                order.id,
                Some(payment_id),
                Some(state),
                note.as_deref(),
            )
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(|| ApiError::not_found("Order"))?;
            fulfil(pool, &paid).await?;
        }
        STATE_PARTIAL => {
            if order.status != "paid" {
                money_repo::mark_failed(
                    pool,
                    order.id,
                    false,
                    Some(
                        "Underpaid: the provider reported a partial payment. No coins were \
                         delivered; an admin must review the order.",
                    ),
                )
                .await
                .map_err(ApiError::internal)?;
                money_repo::set_provider_status(pool, order.id, STATE_PARTIAL)
                    .await
                    .map_err(ApiError::internal)?;
            }
        }
        STATE_EXPIRED => {
            if order.status != "paid" && order.status != "refunded" {
                money_repo::mark_expired(pool, order.id, Some(STATE_EXPIRED))
                    .await
                    .map_err(ApiError::internal)?;
            }
        }
        STATE_FAILED | STATE_REFUNDED => {
            if order.status != "paid" && order.status != "refunded" {
                money_repo::mark_failed(
                    pool,
                    order.id,
                    false,
                    Some("The provider reported a failure."),
                )
                .await
                .map_err(ApiError::internal)?;
                money_repo::set_provider_status(pool, order.id, state)
                    .await
                    .map_err(ApiError::internal)?;
            }
        }
        STATE_PROCESSING => {
            money_repo::set_provider_status(pool, order.id, STATE_PROCESSING)
                .await
                .map_err(ApiError::internal)?;
        }
        _ => {
            money_repo::set_provider_status(pool, order.id, "pending")
                .await
                .map_err(ApiError::internal)?;
        }
    }
    Ok(())
}
