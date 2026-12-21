//! Author earnings and payout requests.
//!
//! An earning row is created by the thing that produced it (`unlock`, `tip`); this module only
//! reports the totals and turns a request into a payout. **A payout never touches the coin wallet**:
//! the money leaves the platform, so the bookkeeping is `author_earnings.paid_out_coins`, and the
//! available total is what is left of the `available` rows.

use kuytu_core::error::ApiError;
use sqlx::MySqlPool;

use crate::dto::money::{
    AuthorEarningDto, EarningsSummaryDto, PayoutRequestCreate, PayoutRequestDto, PayoutStatusUpdate,
};
use crate::repo::wallet as wallet_repo;
use crate::service::settings::SettingsService;
use crate::service::validation;

/// The payment methods the form offers.
const PAYMENT_METHODS: [&str; 3] = ["bank_transfer", "paypal", "other"];
/// The statuses an admin may set.
const PAYOUT_STATUSES: [&str; 4] = ["approved", "rejected", "paid", "failed"];

/// Pending / available / paid-out totals plus the earnings ledger.
pub async fn summary(
    pool: &MySqlPool,
    settings: &SettingsService,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> Result<EarningsSummaryDto, ApiError> {
    let (pending, available, paid_out) = wallet_repo::earning_totals(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    let rows = wallet_repo::earnings(pool, user_id, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = wallet_repo::earning_count(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(EarningsSummaryDto {
        user_id,
        pending,
        available,
        paid_out,
        wallet_balance: wallet_repo::balance(pool, user_id)
            .await
            .map_err(ApiError::internal)?,
        minimum_payout_coins: settings.get_int("MINIMUM_PAYOUT_COINS").max(0),
        earnings: rows.iter().map(AuthorEarningDto::from_row).collect(),
        total,
    })
}

/// The author's own payout requests, newest first.
pub async fn own_payouts(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> Result<Vec<PayoutRequestDto>, ApiError> {
    let rows = wallet_repo::payouts_for_user(pool, user_id, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows.iter().map(PayoutRequestDto::from_row).collect())
}

/// The admin list, optionally filtered by status, with the number the same filter matches.
pub async fn payouts(
    pool: &MySqlPool,
    status: Option<&str>,
    skip: u64,
    limit: u64,
    order: &'static str,
) -> Result<(Vec<PayoutRequestDto>, i64), ApiError> {
    let filters = wallet_repo::PayoutFilters { status };
    let rows = wallet_repo::payouts(pool, &filters, skip, limit, order)
        .await
        .map_err(ApiError::internal)?;
    let total = wallet_repo::payouts_total(pool, &filters)
        .await
        .map_err(ApiError::internal)?;
    let items: Vec<PayoutRequestDto> = rows.iter().map(PayoutRequestDto::from_row).collect();
    Ok((items, total))
}

/// Ask for a payout of available earnings.
///
/// Three refusals, in the order the author meets them: the amount must clear the platform minimum,
/// one open request at a time (otherwise two pending requests could both be paid against the same
/// earnings), and it cannot exceed what is actually available.
pub async fn create_payout(
    pool: &MySqlPool,
    settings: &SettingsService,
    user_id: i64,
    body: &PayoutRequestCreate,
) -> Result<PayoutRequestDto, ApiError> {
    if body.amount < 1 {
        return Err(
            ApiError::validation("Input should be greater than or equal to 1").with_field("amount"),
        );
    }
    if !PAYMENT_METHODS.contains(&body.payment_method.as_str()) {
        return Err(ApiError::validation(
            "String should match pattern '^(bank_transfer|paypal|other)$'",
        )
        .with_field("payment_method"));
    }
    let notes = match body.notes.as_deref() {
        Some(value) if !value.trim().is_empty() => {
            let cleaned = validation::sanitize_multiline(value)
                .map_err(|reason| ApiError::validation(reason).with_field("notes"))?;
            if cleaned.chars().count() > 500 {
                return Err(
                    ApiError::validation("String should have at most 500 characters")
                        .with_field("notes"),
                );
            }
            Some(cleaned)
        }
        _ => None,
    };

    let minimum = settings.get_int("MINIMUM_PAYOUT_COINS").max(1);
    if body.amount < minimum {
        return Err(
            ApiError::validation(format!("The minimum payout is {minimum} coins"))
                .with_field("amount"),
        );
    }

    let open: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM payout_requests WHERE user_id = ? AND status IN \
         ('pending', 'approved')",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .map_err(ApiError::internal)?;
    if open > 0 {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "PAYOUT_PENDING",
            "You already have a payout request waiting for a decision",
        ));
    }

    let (_pending, available, _paid) = wallet_repo::earning_totals(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    if body.amount > available {
        return Err(ApiError::validation(format!(
            "Only {available} coins are available to withdraw"
        ))
        .with_field("amount"));
    }

    let row = wallet_repo::create_payout(
        pool,
        user_id,
        body.amount,
        &body.payment_method,
        notes.as_deref(),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(PayoutRequestDto::from_row(&row))
}

/// Approve, reject, pay or fail a payout request (admin only).
///
/// A decision is final: the request must not already be rejected/paid/failed, so a second admin
/// cannot re-decide one that has moved money. Paying consumes the author's available earnings,
/// which is what stops the same coins being paid twice.
/// Apply an operator's decision to a payout request.
///
/// **One transaction, one lock.** The request is read with `FOR UPDATE`, refused when it is already
/// decided, the earnings are debited under the same lock, and the decision is written with a
/// compare-and-set. Before ADR-120 these were three independent steps: two operators both read
/// `pending`, both debited (two earnings rows, so nothing capped it), and the author lost the
/// forwarded amount twice — measured at 200 coins for a 100-coin payout.
pub async fn update_payout(
    pool: &MySqlPool,
    actor_id: i64,
    payout_id: i64,
    body: &PayoutStatusUpdate,
) -> Result<PayoutRequestDto, ApiError> {
    if !PAYOUT_STATUSES.contains(&body.status.as_str()) {
        return Err(ApiError::validation(
            "String should match pattern '^(approved|rejected|paid|failed)$'",
        )
        .with_field("status"));
    }
    let notes = match body.notes.as_deref() {
        Some(value) if !value.trim().is_empty() => Some(
            validation::sanitize_multiline(value)
                .map_err(|reason| ApiError::validation(reason).with_field("notes"))?,
        ),
        _ => None,
    };

    let mut tx = pool.begin().await.map_err(ApiError::internal)?;
    let request = wallet_repo::payout_for_update(&mut tx, payout_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Payout request"))?;
    if matches!(request.status.as_str(), "rejected" | "paid" | "failed") {
        // Dropping the transaction rolls back nothing — it only releases the lock.
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "PAYOUT_ALREADY_DECIDED",
            "This payout request was already decided",
        ));
    }

    if body.status == "paid" {
        wallet_repo::consume_available_earnings_in_tx(&mut tx, request.user_id, request.amount)
            .await
            .map_err(ApiError::internal)?;
    }

    let written = wallet_repo::update_payout_in_tx(
        &mut tx,
        payout_id,
        &body.status,
        notes.as_deref(),
        actor_id,
    )
    .await
    .map_err(ApiError::internal)?;
    if !written {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "PAYOUT_ALREADY_DECIDED",
            "This payout request was already decided",
        ));
    }
    tx.commit().await.map_err(ApiError::internal)?;

    let updated = wallet_repo::payout(pool, payout_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Payout request"))?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "payout_status",
        "payout_request",
        payout_id,
        &serde_json::json!({
            "from": request.status,
            "to": body.status,
            "amount": request.amount,
        }),
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::notification::create(
        pool,
        request.user_id,
        "payout_status",
        None,
        None,
        &serde_json::json!({ "status": body.status, "amount": request.amount }),
    )
    .await
    .map_err(ApiError::internal)?;

    Ok(PayoutRequestDto::from_row(&updated))
}
