//! Money rules: the wallet, purchases, chapter unlocks, tips and admin adjustments.
//!
//! Every balance change goes through [`repo::wallet::apply_in_tx`], which is idempotent by key and
//! refuses a negative balance. This module decides *whether* a change is allowed; the repository
//! decides *how* it is recorded.
//!
//! Three facts shape the code:
//!
//! 1. **An idempotent replay is not an error.** A retried purchase answers the same ledger row with
//!    `replayed: true` — the client asked twice, the coins moved once.
//! 2. **A charge and what it bought share one commit.** An unlock writes the ledger row, the unlock
//!    row, the author's earning and the notification in one transaction (B-90); a tip writes both
//!    wallets, the tip row and the earning the same way. A request that fails halfway moves no
//!    coins, so there is no state to repair by hand.
//! 3. **A replay reconciles what it can prove.** When the ledger row exists but a chapter unlock
//!    row does not, the row is rebuilt from the ledger. A tip is the exception: nothing in the
//!    ledger identifies which tip row the credit belongs to, so a missing tip row is refused
//!    (`409`) rather than guessed at — a state the one-transaction write can no longer produce.

use kuytu_core::error::ApiError;
use sqlx::{MySql, MySqlPool, Transaction};

use crate::dto::money::{
    ChapterUnlockDto, CoinPurchaseDto, CoinPurchaseRequest, CoinTransactionDto, EarningsReleaseDto,
    TipConfigDto, TipDto, TipRequest, WalletDto,
};
use crate::model::money::{TipRow, TransactionRow, UnlockRow};
use crate::repo::wallet as wallet_repo;
use crate::repo::wallet::{Applied, LedgerEntry};
use crate::service::settings::SettingsService;
use crate::service::validation;

/// A purchase larger than this is refused even when the setting allows it: the value is the
/// request's own ceiling in the schema.
const MAX_PURCHASE_CEILING: i64 = 100_000;
/// The schema's tip ceiling.
const MAX_TIP_CEILING: i64 = 10_000;

/// The ledger type names. They are contract: a wallet history is grouped by them.
pub const TX_PURCHASE: &str = "purchase";
/// See [`TX_PURCHASE`].
pub const TX_UNLOCK: &str = "unlock";
/// See [`TX_PURCHASE`].
pub const TX_TIP: &str = "tip";
/// See [`TX_PURCHASE`].
pub const TX_SUBSCRIPTION: &str = "subscription";
/// See [`TX_PURCHASE`].
pub const TX_REFUND: &str = "refund";
/// See [`TX_PURCHASE`].
pub const TX_ADMIN_ADJUSTMENT: &str = "admin_adjustment";
/// See [`TX_PURCHASE`].
pub const TX_EARNING_RELEASE: &str = "earning_release";

/// The wallet and a page of its ledger.
pub async fn wallet(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> Result<WalletDto, ApiError> {
    let row = wallet_repo::wallet(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    let transactions = wallet_repo::transactions(pool, user_id, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = wallet_repo::transaction_count(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(WalletDto {
        user_id,
        balance: row.balance,
        transactions: transactions
            .iter()
            .map(CoinTransactionDto::from_row)
            .collect(),
        total,
        skip,
        limit,
    })
}

/// Credit coins directly. Development only: production coins arrive through a verified webhook.
pub async fn purchase(
    pool: &MySqlPool,
    settings: &SettingsService,
    config: &kuytu_core::config::Config,
    user_id: i64,
    body: &CoinPurchaseRequest,
) -> Result<CoinPurchaseDto, ApiError> {
    if config.is_production() {
        return Err(ApiError::forbidden(
            "Direct coin purchases are only available with the mock payment provider",
        ));
    }
    if body.coins < 1 {
        return Err(
            ApiError::validation("Input should be greater than or equal to 1").with_field("coins"),
        );
    }
    if !(8..=100).contains(&body.idempotency_key.chars().count()) {
        return Err(ApiError::validation(
            "String should have at least 8 and at most 100 characters",
        )
        .with_field("idempotency_key"));
    }
    if !body
        .idempotency_key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-'))
    {
        return Err(
            ApiError::validation("String should match pattern '^[A-Za-z0-9:_-]+$'")
                .with_field("idempotency_key"),
        );
    }

    let configured_max = settings.get_int("MAXIMUM_COIN_PURCHASE").max(1);
    let maximum = configured_max.min(MAX_PURCHASE_CEILING);
    if body.coins > maximum {
        return Err(ApiError::validation(format!(
            "A single purchase is limited to {maximum} coins"
        ))
        .with_field("coins"));
    }

    let key = format!("purchase:{user_id}:{}", body.idempotency_key);
    let result = wallet_repo::apply(
        pool,
        &LedgerEntry {
            user_id,
            amount: body.coins,
            kind: TX_PURCHASE,
            idempotency_key: &key,
            reference_type: Some("payment"),
            reference_id: None,
        },
    )
    .await
    .map_err(ApiError::internal)?;

    match result {
        Ok(Applied::Created(row)) => Ok(CoinPurchaseDto {
            coins_added: row.amount,
            balance: row.balance_after,
            replayed: false,
            transaction: CoinTransactionDto::from_row(&row),
        }),
        Ok(Applied::Replayed(row)) => Ok(CoinPurchaseDto {
            coins_added: row.amount,
            balance: row.balance_after,
            replayed: true,
            transaction: CoinTransactionDto::from_row(&row),
        }),
        Err(short) => Err(insufficient(short.available, short.required)),
    }
}

/// The 402 the ledger's refusal becomes. The code is contract: the frontend offers a top-up.
pub fn insufficient(available: i64, required: i64) -> ApiError {
    ApiError::new(
        http::StatusCode::PAYMENT_REQUIRED,
        "COIN_INSUFFICIENT",
        format!("Insufficient balance: {available} available, {required} required"),
    )
}

/// Buy access to a paid chapter exactly once.
///
/// A free chapter, the author's own chapter and an already-bought one all answer
/// `already_unlocked: true` with no ledger row: "you may read it" is the only thing the caller
/// needs, and inventing a zero-coin transaction would pollute the history.
///
/// The charge, the unlock row, the author's earning and the notification are **one commit**
/// (B-90). The old code charged first and recorded afterwards, so a crash between the two left a
/// paid reader locked; now such a request moves nothing at all, and a replay rebuilds whatever the
/// ledger row promised.
pub async fn unlock_chapter(
    pool: &MySqlPool,
    settings: &SettingsService,
    story_id: i64,
    chapter_id: i64,
    user_id: i64,
) -> Result<ChapterUnlockDto, ApiError> {
    let story = crate::repo::story::get_by_id(pool, story_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Story"))?;
    let chapter = crate::repo::chapter::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none() && row.story_id == story_id)
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    if chapter.status != "published" {
        return Err(ApiError::validation(
            "Only published chapters can be unlocked",
        ));
    }

    let balance = wallet_repo::balance(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    let price = if chapter.is_free {
        0
    } else {
        chapter.price_coins.max(0)
    };
    if price <= 0 || story.author_id == user_id {
        return Ok(ChapterUnlockDto {
            chapter_id,
            unlocked: true,
            already_unlocked: true,
            price_paid: 0,
            balance,
            transaction: None,
        });
    }

    let share_percent = settings.get_int("AUTHOR_UNLOCK_SHARE_PERCENT").max(0);
    let hold_days = settings.get_int("COIN_EARNINGS_HOLD_DAYS").max(0);

    if let Some(existing) = wallet_repo::unlock(pool, user_id, chapter_id)
        .await
        .map_err(ApiError::internal)?
    {
        // A purchase exists, so the reader may read. The author's earning is verified in the same
        // breath: a crash between the purchase row and the earning must not cost them their share.
        repair_unlock_earning(pool, &existing, story.author_id, share_percent, hold_days).await?;
        return Ok(ChapterUnlockDto {
            chapter_id,
            unlocked: true,
            already_unlocked: true,
            price_paid: existing.price_at_time,
            balance,
            transaction: None,
        });
    }

    let key = format!("unlock:{user_id}:{chapter_id}");

    let mut tx = pool.begin().await.map_err(ApiError::internal)?;
    let applied = wallet_repo::apply_in_tx(
        &mut tx,
        &LedgerEntry {
            user_id,
            amount: -price,
            kind: TX_UNLOCK,
            idempotency_key: &key,
            reference_type: Some("chapter"),
            reference_id: Some(chapter_id),
        },
    )
    .await
    .map_err(ApiError::internal)?;

    let row = match applied {
        Ok(Applied::Created(row)) => row,
        Ok(Applied::Replayed(row)) => {
            // The ledger already holds this charge, so the purchase happened. If the rows behind it
            // are missing — the crash this fix is about — they are rebuilt from the ledger row
            // instead of answering "already unlocked" into a 402.
            let unlock = ensure_unlock_rows(
                &mut tx,
                user_id,
                chapter_id,
                story.author_id,
                &row,
                share_percent,
                hold_days,
            )
            .await?;
            tx.commit().await.map_err(ApiError::internal)?;
            return Ok(ChapterUnlockDto {
                chapter_id,
                unlocked: true,
                already_unlocked: true,
                price_paid: unlock.price_at_time,
                balance: row.balance_after,
                transaction: Some(CoinTransactionDto::from_row(&row)),
            });
        }
        Err(short) => {
            tx.rollback().await.map_err(ApiError::internal)?;
            return Err(insufficient(short.available, short.required));
        }
    };

    let unlock = ensure_unlock_rows(
        &mut tx,
        user_id,
        chapter_id,
        story.author_id,
        &row,
        share_percent,
        hold_days,
    )
    .await?;

    // Same commit: a rolled-back purchase must never tell an author that coins arrived.
    crate::repo::notification::create_in_tx(
        &mut tx,
        story.author_id,
        "chapter_unlocked",
        Some(story_id),
        Some(chapter_id),
        &serde_json::json!({
            "chapter_id": chapter_id,
            "story_id": story_id,
            "title": chapter.title,
            "price_coins": unlock.price_at_time,
            "author_share": unlock.price_at_time * share_percent / 100,
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;

    Ok(ChapterUnlockDto {
        chapter_id,
        unlocked: true,
        already_unlocked: false,
        price_paid: unlock.price_at_time,
        balance: row.balance_after,
        transaction: Some(CoinTransactionDto::from_row(&row)),
    })
}

/// Make sure a charged unlock has both rows the charge promised: the purchase and the earning.
///
/// `charge` is the ledger row that took the coins, so `-charge.amount` is what the reader paid.
/// Running it twice changes nothing, which is what makes it usable on the replay path.
async fn ensure_unlock_rows(
    tx: &mut Transaction<'_, MySql>,
    user_id: i64,
    chapter_id: i64,
    author_id: i64,
    charge: &TransactionRow,
    share_percent: i64,
    hold_days: i64,
) -> Result<UnlockRow, ApiError> {
    let unlock = match wallet_repo::unlock_in_tx(tx, user_id, chapter_id)
        .await
        .map_err(ApiError::internal)?
    {
        Some(row) => row,
        None => wallet_repo::create_unlock_in_tx(
            tx,
            user_id,
            chapter_id,
            (-charge.amount).max(0),
            charge.id,
        )
        .await
        .map_err(ApiError::internal)?,
    };

    let share = unlock.price_at_time * share_percent / 100;
    ensure_earning_in_tx(tx, &unlock, author_id, share, hold_days).await?;
    Ok(unlock)
}

/// One transaction that repairs the earning behind an existing purchase, if it is missing.
async fn repair_unlock_earning(
    pool: &MySqlPool,
    unlock: &UnlockRow,
    author_id: i64,
    share_percent: i64,
    hold_days: i64,
) -> Result<(), ApiError> {
    let share = unlock.price_at_time * share_percent / 100;
    if share <= 0 {
        return Ok(());
    }
    let mut tx = pool.begin().await.map_err(ApiError::internal)?;
    ensure_earning_in_tx(&mut tx, unlock, author_id, share, hold_days).await?;
    tx.commit().await.map_err(ApiError::internal)
}

/// Insert the author's share unless it is already recorded for this purchase.
async fn ensure_earning_in_tx(
    tx: &mut Transaction<'_, MySql>,
    unlock: &UnlockRow,
    author_id: i64,
    share: i64,
    hold_days: i64,
) -> Result<(), ApiError> {
    if share <= 0
        || wallet_repo::earning_for_source_in_tx(tx, "unlock", unlock.id)
            .await
            .map_err(ApiError::internal)?
            .is_some()
    {
        return Ok(());
    }
    wallet_repo::create_earning_in_tx(
        tx,
        author_id,
        share,
        "unlock",
        unlock.id,
        "pending",
        Some(chrono::Utc::now().naive_utc() + chrono::Duration::days(hold_days)),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(())
}

/// The public tip bounds.
pub async fn tip_config(settings: &SettingsService) -> Result<TipConfigDto, ApiError> {
    Ok(TipConfigDto {
        minimum: settings.get_int("MINIMUM_TIP_COINS").max(0),
        maximum: settings.get_int("MAXIMUM_TIP_COINS").max(0),
        platform_fee_percent: settings.get_int("TIP_PLATFORM_FEE_PERCENT").clamp(0, 100),
    })
}

/// Send a tip to an author. The author receives the net amount, and an earning row records it.
///
/// The debit, the tip row, the credit, the earning and the notification are **one commit** (B-90),
/// so a sender is never charged for a tip the author did not receive. Both wallets are locked in
/// ascending id order first; a replay rebuilds whatever the debit promised.
pub async fn tip_author(
    pool: &MySqlPool,
    settings: &SettingsService,
    author_id: i64,
    user_id: i64,
    body: &TipRequest,
) -> Result<TipDto, ApiError> {
    if author_id == user_id {
        return Err(ApiError::validation("You cannot tip yourself").with_field("amount"));
    }
    let minimum = settings.get_int("MINIMUM_TIP_COINS").max(1);
    let maximum = settings
        .get_int("MAXIMUM_TIP_COINS")
        .min(MAX_TIP_CEILING)
        .max(minimum);
    if body.amount < minimum {
        return Err(
            ApiError::validation(format!("The minimum tip is {minimum} coins"))
                .with_field("amount"),
        );
    }
    if body.amount > maximum {
        return Err(
            ApiError::validation(format!("The maximum tip is {maximum} coins"))
                .with_field("amount"),
        );
    }

    crate::service::user::ensure_exists(pool, author_id).await?;
    // Only an author with published work can receive tips: the form is on a story page.
    let published: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM stories WHERE author_id = ? AND status = 'published' \
         AND deleted_at IS NULL",
    )
    .bind(author_id)
    .fetch_one(pool)
    .await
    .map_err(ApiError::internal)?;
    if published == 0 {
        return Err(ApiError::validation(
            "The recipient has no published stories",
        ));
    }

    let message = match body.message.as_deref() {
        Some(value) if !value.trim().is_empty() => {
            let cleaned = validation::sanitize_line(value)
                .map_err(|reason| ApiError::validation(reason).with_field("message"))?;
            if cleaned.chars().count() > 500 {
                return Err(
                    ApiError::validation("String should have at most 500 characters")
                        .with_field("message"),
                );
            }
            Some(cleaned)
        }
        _ => None,
    };

    // The client key is optional; without one the tip is a genuinely new transfer.
    let raw_key = body
        .idempotency_key
        .clone()
        .filter(|key| !key.is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
    if let Some(key) = body.idempotency_key.as_deref().filter(|k| !k.is_empty()) {
        if !(8..=100).contains(&key.chars().count())
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-'))
        {
            return Err(
                ApiError::validation("String should match pattern '^[A-Za-z0-9:_-]+$'")
                    .with_field("idempotency_key"),
            );
        }
    }

    let key = format!("tip:{user_id}:{raw_key}");
    let fee = body.amount * settings.get_int("TIP_PLATFORM_FEE_PERCENT").clamp(0, 100) / 100;
    let net = body.amount - fee;

    let mut tx = pool.begin().await.map_err(ApiError::internal)?;
    // Both wallets are locked in ascending id order before either is written, so two tips in
    // opposite directions cannot deadlock in InnoDB.
    wallet_repo::lock_wallets(&mut tx, &[user_id, author_id])
        .await
        .map_err(ApiError::internal)?;

    let applied = wallet_repo::apply_in_tx(
        &mut tx,
        &LedgerEntry {
            user_id,
            amount: -body.amount,
            kind: TX_TIP,
            idempotency_key: &key,
            reference_type: Some("user"),
            reference_id: Some(author_id),
        },
    )
    .await
    .map_err(ApiError::internal)?;

    let tip = match applied {
        Ok(Applied::Created(row)) => {
            let tip = create_tip_rows(
                &mut tx,
                user_id,
                author_id,
                body.amount,
                fee,
                net,
                row.id,
                message.as_deref(),
            )
            .await?;
            credit_tip(&mut tx, &tip, net).await?;
            crate::repo::notification::create_in_tx(
                &mut tx,
                author_id,
                "tip_received",
                None,
                None,
                &serde_json::json!({
                    "tip_id": tip.id,
                    "amount": body.amount,
                    "net_amount": net,
                    "message": message,
                }),
            )
            .await
            .map_err(ApiError::internal)?;
            tip
        }
        Ok(Applied::Replayed(row)) => {
            // The debit is in the ledger, so the tip was recorded — unless the row is gone, which
            // only the pre-B-90 two-transaction code could produce. A tip cannot be rebuilt from
            // the ledger (its id is what keys the credit and the earning), so this refuses instead
            // of inventing a second tip. The state is unreachable for new requests.
            wallet_repo::lock_transaction(&mut tx, row.id)
                .await
                .map_err(ApiError::internal)?;
            wallet_repo::tip_by_transaction_in_tx(&mut tx, row.id)
                .await
                .map_err(ApiError::internal)?
                .ok_or_else(|| {
                    ApiError::new(
                        http::StatusCode::CONFLICT,
                        "TIP_IN_PROGRESS",
                        "This tip is still being processed",
                    )
                })?
        }
        Err(short) => {
            tx.rollback().await.map_err(ApiError::internal)?;
            return Err(insufficient(short.available, short.required));
        }
    };

    tx.commit().await.map_err(ApiError::internal)?;

    let balance = wallet_repo::balance(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(TipDto::from_row(&tip, balance))
}

/// Insert the tip row itself (the debit's bookkeeping).
#[allow(clippy::too_many_arguments)]
async fn create_tip_rows(
    tx: &mut Transaction<'_, MySql>,
    from_user_id: i64,
    to_user_id: i64,
    amount: i64,
    fee: i64,
    net: i64,
    coin_transaction_id: i64,
    message: Option<&str>,
) -> Result<TipRow, ApiError> {
    wallet_repo::create_tip_in_tx(
        tx,
        from_user_id,
        to_user_id,
        amount,
        fee,
        net,
        coin_transaction_id,
        message,
    )
    .await
    .map_err(ApiError::internal)
}

/// Credit the author's wallet and record the earning, inside the tip's transaction.
///
/// The credit key is derived from the tip id, and the earning is checked by `(source, source_id)`,
/// so the repair path cannot pay an author twice for one tip.
async fn credit_tip(
    tx: &mut Transaction<'_, MySql>,
    tip: &TipRow,
    net: i64,
) -> Result<(), ApiError> {
    if net <= 0 {
        return Ok(());
    }
    let key = format!("tip_credit:{}", tip.id);
    let applied = wallet_repo::apply_in_tx(
        tx,
        &LedgerEntry {
            user_id: tip.to_user_id,
            amount: net,
            kind: TX_TIP,
            idempotency_key: &key,
            reference_type: Some("tip"),
            reference_id: Some(tip.id),
        },
    )
    .await
    .map_err(ApiError::internal)?;
    if let Err(short) = applied {
        // A positive credit cannot be refused. If it ever is, the whole tip must not commit half
        // done: the sender would be charged and the author unpaid.
        return Err(ApiError::internal(format!(
            "the author's credit was refused: {} available, {} required",
            short.available, short.required
        )));
    }
    if wallet_repo::earning_for_source_in_tx(tx, "tip", tip.id)
        .await
        .map_err(ApiError::internal)?
        .is_none()
    {
        wallet_repo::create_earning_in_tx(
            tx,
            tip.to_user_id,
            net,
            "tip",
            tip.id,
            "available",
            None,
        )
        .await
        .map_err(ApiError::internal)?;
    }
    Ok(())
}

/// Add or remove coins from a wallet (admin only, audited, reason mandatory).
pub async fn admin_adjust(
    pool: &MySqlPool,
    actor_id: i64,
    user_id: i64,
    amount: i64,
    reason: &str,
) -> Result<CoinTransactionDto, ApiError> {
    if amount == 0 {
        return Err(
            ApiError::validation("The adjustment amount cannot be zero").with_field("amount")
        );
    }
    let reason = validation::sanitize_line(reason)
        .map_err(|message| ApiError::validation(message).with_field("reason"))?;
    if reason.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("reason"),
        );
    }
    crate::service::user::ensure_exists(pool, user_id).await?;

    let key = format!("admin_adjust:{}", uuid::Uuid::new_v4().simple());
    let applied = wallet_repo::apply(
        pool,
        &LedgerEntry {
            user_id,
            amount,
            kind: TX_ADMIN_ADJUSTMENT,
            idempotency_key: &key,
            reference_type: Some("user"),
            reference_id: Some(user_id),
        },
    )
    .await
    .map_err(ApiError::internal)?;

    let row = match applied {
        Ok(Applied::Created(row)) | Ok(Applied::Replayed(row)) => row,
        Err(short) => return Err(insufficient(short.available, short.required)),
    };
    crate::repo::audit::create(
        pool,
        actor_id,
        "wallet_adjust",
        "user",
        user_id,
        &serde_json::json!({
            "amount": amount,
            "reason": reason,
            "transaction_id": row.id,
        }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(CoinTransactionDto::from_row(&row))
}

/// Release every mature pending earning to `available`.
pub async fn release_earnings(
    pool: &MySqlPool,
    actor_id: i64,
) -> Result<EarningsReleaseDto, ApiError> {
    let (released, credited) = wallet_repo::release_due_earnings(pool)
        .await
        .map_err(ApiError::internal)?;
    if released > 0 {
        crate::repo::audit::create(
            pool,
            actor_id,
            "earnings_release",
            "author_earning",
            0,
            &serde_json::json!({ "released": released, "credited_coins": credited }),
        )
        .await
        .map_err(ApiError::internal)?;
    }
    Ok(EarningsReleaseDto {
        released,
        credited_coins: credited,
    })
}
