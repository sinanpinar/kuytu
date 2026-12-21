//! Account self-service: the data export and the deletion grace window (ADR-030).
//!
//! The export holds what the reader **owns** — their profile minus secrets, their stories and
//! chapters, their comments, their engagement ids, their money and their notifications. Deletion
//! needs the password and the word `delete`, closes every session, unpublishes the author's stories
//! and starts the grace window; the coin balance is reported but never transferred or refunded.

use kuytu_core::error::ApiError;
use serde_json::{Value, json};
use sqlx::MySqlPool;

use crate::repo::account as account_repo;
use crate::service::settings::SettingsService;

/// Build the export document for one account.
pub async fn export(pool: &MySqlPool, user_id: i64) -> Result<Value, ApiError> {
    let user = crate::service::user::ensure_exists(pool, user_id).await?;
    let stories = account_repo::stories(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    let comments = account_repo::comments(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    let engagement = account_repo::engagement(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    let money = account_repo::money(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    let notifications = account_repo::notifications(pool, user_id)
        .await
        .map_err(ApiError::internal)?;

    Ok(json!({
        "exported_at": chrono::Utc::now().to_rfc3339(),
        "schema_version": 1,
        "profile": {
            "id": user.id,
            "username": user.username,
            "email": user.email,
            "display_name": user.display_name,
            "biography": user.biography,
            "role": user.role,
            "email_verified_at": user.email_verified_at.map(|value| value.to_string()),
            // What the reader actually agreed to and when. `null` only for a staff account created
            // outside the sign-up flow, which never accepted the terms.
            "accepted_terms_at": user.accept_terms_at.map(|value| value.to_string()),
            "terms_version": user.terms_version,
            "created_at": user.created_at.to_string(),
            "updated_at": user.updated_at.to_string(),
        },
        "stories": stories.iter().map(|story| json!({
            "id": story.id,
            "title": story.title,
            "description": story.description,
            "status": story.status,
            "word_count": story.word_count,
            "is_ai_generated": story.is_ai_generated,
            "published_at": story.published_at,
            "created_at": story.created_at,
            "updated_at": story.updated_at,
            "categories": story.categories,
            "tags": story.tags,
            "chapters": story.chapters.iter().map(|chapter| json!({
                "id": chapter.id,
                "story_id": chapter.story_id,
                "title": chapter.title,
                "ordering": chapter.ordering,
                "status": chapter.status,
                "word_count": chapter.word_count,
                "is_free": chapter.is_free,
                "price_coins": chapter.price_coins,
                "published_at": chapter.published_at,
                "created_at": chapter.created_at,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "comments": comments.iter().map(|comment| json!({
            "id": comment.id,
            "story_id": comment.story_id,
            "story_title": comment.story_title,
            "chapter_id": comment.chapter_id,
            "body": comment.body,
            "created_at": comment.created_at,
        })).collect::<Vec<_>>(),
        "engagement": {
            "liked_story_ids": engagement.liked_story_ids,
            "favorite_story_ids": engagement.favorite_story_ids,
            "followed_author_ids": engagement.followed_author_ids,
            "reading_progress": engagement.reading_progress,
            "unlocks": engagement.unlocks,
            "tips_sent": engagement.tips_sent,
        },
        "money": {
            "wallet": {
                "balance": money.balance,
                "transactions": money.transactions,
            },
            "orders": money.orders,
            "subscriptions": money.subscriptions,
            "earnings": money.earnings,
        },
        "notifications": notifications.iter().map(|notification| json!({
            "id": notification.id,
            "type": notification.r#type,
            "story_id": notification.story_id,
            "chapter_id": notification.chapter_id,
            "is_read": notification.is_read,
            "created_at": notification.created_at,
        })).collect::<Vec<_>>(),
    }))
}

/// Request a deletion: verify the password and confirmation word, then mark the account.
///
/// Returns `(grace_ends_at, coin_balance)`. The caller closes the sessions afterwards, exactly as
/// the Python router does.
pub async fn request_deletion(
    pool: &MySqlPool,
    settings: &SettingsService,
    user_id: i64,
    password: &str,
    confirm: &str,
) -> Result<(String, i64), ApiError> {
    if confirm != "delete" {
        return Err(ApiError::new(
            http::StatusCode::UNPROCESSABLE_ENTITY,
            "DELETION_NOT_CONFIRMED",
            "Type 'delete' to confirm",
        )
        .with_field("confirm"));
    }
    let user = crate::service::user::ensure_exists(pool, user_id).await?;
    let hash = user.password_hash.clone();
    let password = password.to_owned();
    let valid =
        tokio::task::spawn_blocking(move || kuytu_core::crypto::verify_password(&password, &hash))
            .await
            .map_err(ApiError::internal)?;
    if !valid {
        return Err(ApiError::unauthorized("Invalid or expired token"));
    }

    let grace_days = settings.get_int("ACCOUNT_DELETION_GRACE_DAYS").max(1);
    let balance = crate::repo::wallet::balance(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    account_repo::mark_deleted(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        user_id,
        "account_deletion_requested",
        "user",
        user_id,
        &json!({ "grace_days": grace_days, "coin_balance": balance }),
    )
    .await
    .map_err(ApiError::internal)?;
    let grace_ends = chrono::Utc::now() + chrono::Duration::days(grace_days);
    Ok((grace_ends.to_rfc3339(), balance))
}

// ── Grace-window finalisation (the worker's half, ADR-030) ────────────────

/// What one sweep run did; the worker logs it and the admin summary reports it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FinaliseOutcome {
    pub checked: i64,
    pub anonymised: i64,
    pub purged: i64,
    pub skipped: i64,
}

/// Finalise every account whose grace window closed.
///
/// An account that ever held coins, bought something or earned a payout is **kept** — the
/// `RESTRICT` foreign keys reference it and the ledger is append-only — but anonymised, so nothing
/// identifies the reader any more. Its balance stays frozen on the row: never transferred, never
/// refunded. An account with no such history is deleted outright.
///
/// One account's failure does not stop the sweep: the rest are still processed and the failure is
/// counted as `skipped`, because a single malformed row must not block the whole grace queue.
pub async fn finalize_due_accounts(
    pool: &MySqlPool,
    limit: u32,
) -> Result<FinaliseOutcome, ApiError> {
    let settings = SettingsService::load(pool)
        .await
        .map_err(ApiError::internal)?;
    if !settings.get_bool("ACCOUNT_DELETION_SWEEP_ENABLED") {
        return Ok(FinaliseOutcome::default());
    }
    let grace_days = settings.get_int("ACCOUNT_DELETION_GRACE_DAYS").max(1);
    let cutoff = chrono::Utc::now().naive_utc() - chrono::Duration::days(grace_days);
    let due = account_repo::due_deletions(pool, cutoff, limit)
        .await
        .map_err(ApiError::internal)?;

    let mut outcome = FinaliseOutcome {
        checked: due.len() as i64,
        ..Default::default()
    };
    for account in due {
        let result = finalise_one(pool, account.id).await;
        match result {
            Ok(true) => outcome.anonymised += 1,
            Ok(false) => outcome.purged += 1,
            Err(error) => {
                outcome.skipped += 1;
                tracing::warn!(user_id = account.id, %error, "account finalisation skipped");
            }
        }
    }
    Ok(outcome)
}

/// Finalise one account; `Ok(true)` means anonymised, `Ok(false)` means purged.
///
/// The purge is attempted first and its `RESTRICT` refusal is *trusted*: an account that still
/// anchors a row we did not enumerate (another reader's chapter unlock, an admin note, a ledger
/// row) is anonymised instead of failing the sweep. That is why the sweep can never lose books,
/// and why one unusual account no longer blocks the rest of the grace queue.
async fn finalise_one(pool: &MySqlPool, user_id: i64) -> Result<bool, ApiError> {
    let has_history = account_repo::has_financial_history(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    if has_history {
        return anonymise_and_audit(pool, user_id).await.map(|()| true);
    }
    match account_repo::purge(pool, user_id).await {
        Ok(()) => {
            crate::repo::audit::create_actor(
                pool,
                None,
                None,
                "account_finalised",
                "user",
                user_id,
                &json!({ "outcome": "purged", "automated": true }),
            )
            .await
            .map_err(ApiError::internal)?;
            Ok(false)
        }
        Err(error) if is_fk_restriction(database_code(&error).as_deref()) => {
            tracing::info!(
                user_id,
                "account purge blocked by a foreign key; anonymising instead"
            );
            anonymise_and_audit(pool, user_id).await.map(|()| true)
        }
        Err(error) => Err(ApiError::internal(error)),
    }
}

/// The MySQL error code, when the failure came from the database rather than the transport.
fn database_code(error: &sqlx::Error) -> Option<String> {
    error
        .as_database_error()
        .and_then(|failure| failure.code())
        .map(|code| code.into_owned())
}

/// `1451` is `ER_ROW_IS_REFERENCED_2` (a `RESTRICT`/`NO ACTION` foreign key refused the delete),
/// `1217` is `ER_ROW_IS_REFERENCED` — the same refusal from MySQL 5.7-era servers.
fn is_fk_restriction(code: Option<&str>) -> bool {
    matches!(code, Some("1451") | Some("1217"))
}

/// Replace the identifying fields and record why the row stays.
async fn anonymise_and_audit(pool: &MySqlPool, user_id: i64) -> Result<(), ApiError> {
    account_repo::anonymise(pool, user_id)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create_actor(
        pool,
        None,
        None,
        "account_finalised",
        "user",
        user_id,
        &json!({ "outcome": "anonymised", "automated": true }),
    )
    .await
    .map_err(ApiError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_restrict_codes_fall_back_to_anonymising() {
        // 1451/1217 mean "a RESTRICT foreign key refused this delete"; anything else is a real
        // failure and must not be swallowed into an anonymise.
        assert!(is_fk_restriction(Some("1451")));
        assert!(is_fk_restriction(Some("1217")));
        assert!(!is_fk_restriction(Some("1062")));
        assert!(!is_fk_restriction(Some("1146")));
        assert!(!is_fk_restriction(None));
    }
}
