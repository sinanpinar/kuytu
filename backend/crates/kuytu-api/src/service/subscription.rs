//! Subscription plans and coin-paid periods.
//!
//! **Plans are bought with coins, never through a payment provider.** A card/crypto checkout tops
//! up the wallet; the subscription itself is a debit of the plan price. That is why
//! `POST /orders` refuses a `subscription` order: there is no fiat price to charge.
//!
//! The ledger row comes first, and its idempotency key is the whole retry story: a replayed purchase
//! returns the period it already bought and reports `coins_spent: 0`, so a double click can never
//! charge twice or start two periods.

use chrono::Timelike;
use kuytu_core::error::ApiError;
use sqlx::MySqlPool;

use crate::dto::money::{
    SubscriptionPlanCreate, SubscriptionPlanDto, SubscriptionPlanUpdate, SubscriptionPurchaseDto,
    UserSubscriptionDto,
};
use crate::repo::monetization as money_repo;
use crate::repo::monetization::PlanChanges;
use crate::repo::wallet::{Applied, LedgerEntry};
use crate::service::validation;
use crate::service::wallet::{TX_SUBSCRIPTION, insufficient};

/// The active plans the pricing page shows.
pub async fn active_plans(pool: &MySqlPool) -> Result<Vec<SubscriptionPlanDto>, ApiError> {
    let rows = money_repo::plans(pool, true)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows.iter().map(SubscriptionPlanDto::from_row).collect())
}

/// Every plan, inactive included (the admin list), with the number the same filter matches.
pub async fn all_plans(
    pool: &MySqlPool,
    skip: u64,
    limit: u64,
) -> Result<(Vec<SubscriptionPlanDto>, i64), ApiError> {
    let filters = money_repo::PlanFilters { active_only: false };
    let rows = money_repo::plans_paged(pool, &filters, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = money_repo::plans_total(pool, &filters)
        .await
        .map_err(ApiError::internal)?;
    let items: Vec<SubscriptionPlanDto> = rows.iter().map(SubscriptionPlanDto::from_row).collect();
    Ok((items, total))
}

/// The subscription that currently decides an account's benefits.
pub async fn current(
    pool: &MySqlPool,
    user_id: i64,
) -> Result<Option<UserSubscriptionDto>, ApiError> {
    let Some(row) = money_repo::active_subscription(pool, user_id)
        .await
        .map_err(ApiError::internal)?
    else {
        return Ok(None);
    };
    let plan = money_repo::plan(pool, row.plan_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Some(UserSubscriptionDto::from_row(&row, plan.as_ref())))
}

/// Every subscription (the admin list), newest period first.
pub async fn all_subscriptions(
    pool: &MySqlPool,
    status: Option<&str>,
    skip: u64,
    limit: u64,
) -> Result<(Vec<UserSubscriptionDto>, i64), ApiError> {
    let filters = money_repo::SubscriptionFilters { status };
    let rows = money_repo::subscriptions(pool, &filters, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = money_repo::subscriptions_total(pool, &filters)
        .await
        .map_err(ApiError::internal)?;
    let plans = money_repo::plans(pool, false)
        .await
        .map_err(ApiError::internal)?;
    let items: Vec<UserSubscriptionDto> = rows
        .iter()
        .map(|row| {
            let plan = plans.iter().find(|plan| plan.id == row.plan_id);
            UserSubscriptionDto::from_row(row, plan)
        })
        .collect();
    Ok((items, total))
}

/// Create a plan (admin only). A duplicate name is a 409, not a 500.
pub async fn create_plan(
    pool: &MySqlPool,
    actor_id: i64,
    body: &SubscriptionPlanCreate,
) -> Result<SubscriptionPlanDto, ApiError> {
    let name = validation::sanitize_line(&body.name)
        .map_err(|message| ApiError::validation(message).with_field("name"))?;
    if name.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("name"),
        );
    }
    if name.chars().count() > 100 {
        return Err(
            ApiError::validation("String should have at most 100 characters").with_field("name"),
        );
    }
    if !(1..=1_000_000).contains(&body.price) {
        return Err(
            ApiError::validation("Input should be between 1 and 1000000").with_field("price"),
        );
    }
    if !(1..=3650).contains(&body.duration_days) {
        return Err(
            ApiError::validation("Input should be between 1 and 3650").with_field("duration_days")
        );
    }
    if money_repo::plan_id_by_name(pool, &name)
        .await
        .map_err(ApiError::internal)?
        .is_some()
    {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "PLAN_NAME_TAKEN",
            "A subscription plan with this name already exists",
        ));
    }
    let description = match body.description.as_deref() {
        Some(value) if !value.trim().is_empty() => Some(
            validation::sanitize_multiline(value)
                .map_err(|message| ApiError::validation(message).with_field("description"))?,
        ),
        _ => None,
    };
    let benefits = body.benefits.as_ref().map(|value| value.to_string());

    let row = money_repo::create_plan(
        pool,
        &name,
        description.as_deref(),
        body.price,
        body.duration_days,
        benefits.as_deref(),
        body.is_active,
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "subscription_plan_create",
        "subscription_plan",
        row.id,
        &serde_json::json!({ "name": row.name, "price": row.price }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(SubscriptionPlanDto::from_row(&row))
}

/// Update a plan (admin only); existing periods keep their own price.
pub async fn update_plan(
    pool: &MySqlPool,
    actor_id: i64,
    plan_id: i64,
    body: &SubscriptionPlanUpdate,
) -> Result<SubscriptionPlanDto, ApiError> {
    let existing = money_repo::plan(pool, plan_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Subscription plan"))?;

    let name = match body.name.as_deref() {
        Some(value) => {
            let cleaned = validation::sanitize_line(value)
                .map_err(|message| ApiError::validation(message).with_field("name"))?;
            if cleaned.is_empty() {
                return Err(
                    ApiError::validation("String should have at least 1 character")
                        .with_field("name"),
                );
            }
            if cleaned != existing.name
                && money_repo::plan_id_by_name(pool, &cleaned)
                    .await
                    .map_err(ApiError::internal)?
                    .is_some()
            {
                return Err(ApiError::new(
                    http::StatusCode::CONFLICT,
                    "PLAN_NAME_TAKEN",
                    "A subscription plan with this name already exists",
                ));
            }
            Some(cleaned)
        }
        None => None,
    };
    if let Some(price) = body.price {
        if !(1..=1_000_000).contains(&price) {
            return Err(
                ApiError::validation("Input should be between 1 and 1000000").with_field("price"),
            );
        }
    }
    if let Some(duration) = body.duration_days {
        if !(1..=3650).contains(&duration) {
            return Err(ApiError::validation("Input should be between 1 and 3650")
                .with_field("duration_days"));
        }
    }

    let row = money_repo::update_plan(
        pool,
        plan_id,
        &PlanChanges {
            name,
            description: body.description.as_deref().map(|value| {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_owned())
                }
            }),
            price: body.price,
            duration_days: body.duration_days,
            benefits: body.benefits.as_ref().map(|value| Some(value.to_string())),
            is_active: body.is_active,
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Subscription plan"))?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "subscription_plan_update",
        "subscription_plan",
        plan_id,
        &serde_json::json!({ "name": row.name, "price": row.price, "is_active": row.is_active }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(SubscriptionPlanDto::from_row(&row))
}

/// Charge a plan in coins and activate or extend exactly one period.
///
/// **One commit (ADR-102, B-94).** The charge, the period and the notification used to live in three
/// commits, so a crash after the debit charged the reader for a period that never existed — and the
/// retry answered `replayed: true` with whatever period happened to be latest. Now the wallet debit,
/// the insert/extend and the notification commit together, so a failing request moves no coins.
///
/// A replay reconciles what it can prove: the period that the debit bought, read under the same
/// wallet lock. When it is **missing** the request is refused with a `409` and an `ERROR` log rather
/// than inventing a period — the ledger records the price, not whether the payment started a period
/// or extended one, nor the end date (ADR-102 §4).
pub async fn purchase(
    pool: &MySqlPool,
    user_id: i64,
    plan_id: i64,
    idempotency_key: &str,
) -> Result<SubscriptionPurchaseDto, ApiError> {
    let plan = money_repo::plan(pool, plan_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.is_active)
        .ok_or_else(|| ApiError::not_found("Subscription plan"))?;
    if plan.price <= 0 {
        return Err(ApiError::validation("This plan has no coin price"));
    }
    validate_idempotency_key(idempotency_key)?;

    let key = format!("subscription:{user_id}:{idempotency_key}");
    let mut tx = pool.begin().await.map_err(ApiError::internal)?;
    let applied = crate::repo::wallet::apply_in_tx(
        &mut tx,
        &LedgerEntry {
            user_id,
            amount: -plan.price,
            kind: TX_SUBSCRIPTION,
            idempotency_key: &key,
            reference_type: Some("subscription_plan"),
            reference_id: Some(plan.id),
        },
    )
    .await
    .map_err(ApiError::internal)?;

    let row = match applied {
        Ok(Applied::Created(row)) => row,
        Ok(Applied::Replayed(row)) => {
            // Replay: never extend the period again, and never charge for another plan.
            if row.reference_id != Some(plan.id) {
                tx.rollback().await.map_err(ApiError::internal)?;
                return Err(ApiError::new(
                    http::StatusCode::CONFLICT,
                    "IDEMPOTENCY_CONFLICT",
                    "This idempotency key was already used for another plan",
                ));
            }
            let existing = money_repo::latest_subscription_in_tx(&mut tx, user_id)
                .await
                .map_err(ApiError::internal)?;
            // The ledger names the plan, so the period this request may answer with must belong to
            // it. Anything else means the purchase's own period is gone and a *different* one is the
            // latest — which the ledger cannot distinguish, so the request refuses rather than
            // reporting somebody else's period as this purchase's result (ADR-102 §4).
            let Some(existing) = existing.filter(|row| row.plan_id == plan.id) else {
                // The charge exists and the period it bought does not. Only the pre-ADR-102 code
                // could leave this state, and the ledger cannot say what the period should have
                // been, so the request refuses instead of granting invented days.
                tracing::error!(
                    user_id,
                    plan_id = plan.id,
                    ledger_id = row.id,
                    "subscription charge without a matching period: manual reconciliation required"
                );
                tx.rollback().await.map_err(ApiError::internal)?;
                return Err(ApiError::new(
                    http::StatusCode::CONFLICT,
                    "IDEMPOTENCY_CONFLICT",
                    "This purchase was already processed",
                ));
            };
            tx.commit().await.map_err(ApiError::internal)?;
            return Ok(SubscriptionPurchaseDto {
                subscription: UserSubscriptionDto::from_row(&existing, Some(&plan)),
                coins_spent: 0,
                balance: row.balance_after,
                replayed: true,
            });
        }
        Err(short) => {
            tx.rollback().await.map_err(ApiError::internal)?;
            return Err(insufficient(short.available, short.required));
        }
    };

    let subscription = start_or_extend_in_tx(&mut tx, user_id, &plan).await?;

    // Same commit: a rolled-back purchase must never tell a reader a period started.
    crate::repo::notification::create_in_tx(
        &mut tx,
        user_id,
        "subscription_started",
        None,
        None,
        &serde_json::json!({
            "plan_id": plan.id,
            "plan_name": plan.name,
            "coins_spent": plan.price,
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;

    Ok(SubscriptionPurchaseDto {
        subscription: UserSubscriptionDto::from_row(&subscription, Some(&plan)),
        coins_spent: plan.price,
        balance: row.balance_after,
        replayed: false,
    })
}

/// Extend the caller's running subscription by paying its plan price again.
pub async fn renew(
    pool: &MySqlPool,
    user_id: i64,
    idempotency_key: &str,
) -> Result<SubscriptionPurchaseDto, ApiError> {
    let subscription = money_repo::latest_subscription(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Subscription"))?;
    if !matches!(subscription.status.as_str(), "active" | "past_due") {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "SUBSCRIPTION_ENDED",
            "This subscription has ended; buy a plan to start a new period",
        ));
    }
    purchase(
        pool,
        user_id,
        subscription.plan_id,
        &format!("renew:{}:{idempotency_key}", subscription.id),
    )
    .await
}

/// Flag a subscription to end with its paid period (never a clawback).
pub async fn cancel(
    pool: &MySqlPool,
    user_id: i64,
    subscription_id: i64,
) -> Result<UserSubscriptionDto, ApiError> {
    let subscription = money_repo::subscription(pool, subscription_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.user_id == user_id)
        .ok_or_else(|| ApiError::not_found("Subscription"))?;
    let updated = money_repo::cancel_subscription(pool, subscription.id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Subscription"))?;
    let plan = money_repo::plan(pool, updated.plan_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(UserSubscriptionDto::from_row(&updated, plan.as_ref()))
}

/// Create a period, or extend the running one by the plan duration, inside the purchase transaction.
///
/// Lock order matters and is recorded in ADR-102: the wallet row was already locked by
/// `apply_in_tx`, so this read of `user_subscriptions` always comes second. InnoDB therefore never
/// sees two purchases of one account holding the subscription gap and waiting for the wallet.
async fn start_or_extend_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    user_id: i64,
    plan: &crate::model::money::PlanRow,
) -> Result<crate::model::money::SubscriptionRow, ApiError> {
    // `DATETIME` stores whole seconds; truncating keeps the response identical to a later read.
    let now = chrono::Utc::now()
        .naive_utc()
        .with_nanosecond(0)
        .expect("valid nanosecond");
    let duration = chrono::Duration::days(plan.duration_days.max(1));

    if let Some(current) = money_repo::active_subscription_in_tx(tx, user_id, now)
        .await
        .map_err(ApiError::internal)?
    {
        let start = current.current_period_end.max(now);
        return money_repo::extend_subscription_in_tx(tx, current.id, start + duration, None)
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(|| ApiError::not_found("Subscription"));
    }
    money_repo::create_subscription_in_tx(tx, user_id, plan.id, now, now + duration, false)
        .await
        .map_err(ApiError::internal)
}

/// The client key shape the schema documents.
fn validate_idempotency_key(key: &str) -> Result<(), ApiError> {
    let length = key.chars().count();
    if !(8..=64).contains(&length) {
        return Err(ApiError::validation(
            "String should have at least 8 and at most 64 characters",
        )
        .with_field("idempotency_key"));
    }
    if !key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-'))
    {
        return Err(
            ApiError::validation("String should match pattern '^[A-Za-z0-9:_-]+$'")
                .with_field("idempotency_key"),
        );
    }
    Ok(())
}

/// `POST /admin/subscriptions/reminders` — run the expiry reminder sweep now.
///
/// Crypto subscriptions cannot auto-charge, so this is the only warning a reader gets. The sweep is
/// idempotent: a subscription is reminded once, and running it hourly changes nothing.
///
/// The worker calls this without a request, so it loads the settings itself; an HTTP caller passes
/// the request's snapshot through [`send_reminders_with`] instead of paying a second read (B-93).
pub async fn send_reminders(pool: &MySqlPool, days: Option<i64>) -> Result<(i64, i64), ApiError> {
    let settings = crate::service::settings::SettingsService::load(pool)
        .await
        .map_err(ApiError::internal)?;
    send_reminders_with(pool, &settings, days).await
}

/// The sweep itself, with the caller's settings map.
pub async fn send_reminders_with(
    pool: &MySqlPool,
    settings: &crate::service::settings::SettingsService,
    days: Option<i64>,
) -> Result<(i64, i64), ApiError> {
    let lead = days.unwrap_or_else(|| settings.get_int("SUBSCRIPTION_RENEWAL_REMINDER_DAYS"));
    let now = chrono::Utc::now().naive_utc();
    let until = now + chrono::Duration::days(lead.max(1));
    let subscriptions = crate::repo::monetization::expiring_subscriptions(pool, now, until)
        .await
        .map_err(ApiError::internal)?;

    let mut notified = 0i64;
    for (subscription_id, user_id, ends_at) in &subscriptions {
        if crate::repo::monetization::subscription_reminder_sent(pool, *user_id, *subscription_id)
            .await
            .map_err(ApiError::internal)?
        {
            continue;
        }
        let days_left = (*ends_at - now).num_days().max(0);
        crate::repo::notification::create(
            pool,
            *user_id,
            "subscription_expiring",
            None,
            None,
            &serde_json::json!({
                "subscription_id": subscription_id,
                "current_period_end": ends_at.to_string(),
                "days_left": days_left,
                "renew_url": "/subscription",
            }),
        )
        .await
        .map_err(ApiError::internal)?;
        notified += 1;
    }
    Ok((notified, subscriptions.len() as i64))
}
