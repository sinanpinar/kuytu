//! Automation administration: the mode switch, the health payload, the outbox console and the
//! service-account view.
//!
//! Admin only; every mode change is audited. The mode gates service accounts only — a human
//! moderator is never blocked by it (`memory-bank/reference/automation.md` §13).

use kuytu_core::error::ApiError;
use serde_json::{Value, json};
use sqlx::MySqlPool;

use crate::dto::automation::{
    AgreementStatsDto, AutomatedDecisionDto, AutomationStatusDto, OutboxCountsDto, OutboxEventDto,
    ServiceAccountDto, ServiceKeyDto,
};
use crate::repo::automation as automation_repo;
use crate::repo::service_account as account_repo;
use crate::service::automation_rules as rules;

/// The agreement window the console reports over.
const AGREEMENT_WINDOW_DAYS: i64 = 30;
/// How many recent automated decisions the console shows.
const RECENT_DECISIONS_LIMIT: u64 = 10;

/// The stored mode, or `shadow` while it has never been set.
pub async fn mode(pool: &MySqlPool) -> Result<String, ApiError> {
    Ok(automation_repo::mode_row(pool)
        .await
        .map_err(ApiError::internal)?
        .map(|(value, _)| value)
        .unwrap_or_else(|| rules::MODE_SHADOW.to_owned()))
}

/// The console payload: mode, channel state, outbox health, recent decisions and the agreement
/// rate.
pub async fn status(
    pool: &MySqlPool,
    config: &kuytu_core::config::Config,
) -> Result<AutomationStatusDto, ApiError> {
    let row = automation_repo::mode_row(pool)
        .await
        .map_err(ApiError::internal)?;
    let counts = automation_repo::outbox_status_counts(pool)
        .await
        .map_err(ApiError::internal)?;
    let count_of = |status: &str| {
        counts
            .iter()
            .filter(|(name, _)| name == status)
            .map(|(_, count)| *count)
            .sum::<i64>()
    };
    let since = chrono::Utc::now().naive_utc() - chrono::Duration::hours(24);
    let delivered_24h = automation_repo::delivered_since(pool, since)
        .await
        .map_err(ApiError::internal)?;
    let dead_24h = automation_repo::dead_since(pool, since)
        .await
        .map_err(ApiError::internal)?;
    let oldest_pending_at = automation_repo::oldest_pending_at(pool)
        .await
        .map_err(ApiError::internal)?;

    let n8n = crate::service::integration_settings::values(pool, config, "n8n").await?;
    let n8n_enabled = n8n
        .get("enabled")
        .is_some_and(|value| value.eq_ignore_ascii_case("true"));
    let webhook_base_url = n8n
        .get("webhook_story_submitted")
        .cloned()
        .unwrap_or_default();

    let decisions = automation_repo::recent_decisions(pool, RECENT_DECISIONS_LIMIT)
        .await
        .map_err(ApiError::internal)?;
    let recent: Vec<AutomatedDecisionDto> = decisions
        .iter()
        .map(|decision| AutomatedDecisionDto {
            review_id: decision.id,
            target_type: decision.target_type.clone(),
            target_id: decision.target_id,
            decision: decision.decision.clone(),
            confidence: decision
                .confidence
                .as_deref()
                .and_then(|value| value.parse::<f64>().ok()),
            priority: decision.priority.clone(),
            created_at: decision.created_at.to_string(),
        })
        .collect();

    let window = chrono::Utc::now().naive_utc() - chrono::Duration::days(AGREEMENT_WINDOW_DAYS);
    let (compared, agreed) = automation_repo::agreement_counts(pool, window)
        .await
        .map_err(ApiError::internal)?;
    let rate = if compared > 0 {
        Some((agreed as f64 / compared as f64 * 1000.0).round() / 1000.0)
    } else {
        None
    };

    Ok(AutomationStatusDto {
        mode: mode(pool).await?,
        // `null` until an admin changes it: "never set" is not a timestamp.
        mode_updated_at: row.map(|(_, at)| at.to_string()),
        n8n_enabled,
        webhook_base_url,
        event_types: crate::repo::outbox::EVENT_TYPES
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        outbox: OutboxCountsDto {
            pending: count_of("pending"),
            failed: count_of("failed"),
            processing: count_of("processing"),
            dead: count_of("dead"),
            dead_24h,
            delivered_24h,
            oldest_pending_at: oldest_pending_at.map(|value| value.to_string()),
        },
        recent_automated_decisions: recent,
        agreement: AgreementStatsDto {
            compared,
            agreed,
            rate,
        },
    })
}

/// Change the mode (admin only, audited). Selecting the current mode is a no-op.
pub async fn set_mode(
    pool: &MySqlPool,
    config: &kuytu_core::config::Config,
    mode: &str,
    actor_id: i64,
) -> Result<AutomationStatusDto, ApiError> {
    if !rules::MODES.contains(&mode) {
        return Err(ApiError::validation(format!(
            "String should match pattern '^(off|shadow|assist|auto)$'\n  Input: {mode}"
        ))
        .with_field("mode"));
    }
    let previous = self::mode(pool).await?;
    if previous == mode {
        return status(pool, config).await;
    }
    automation_repo::set_mode(pool, mode, actor_id)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "automation_mode_change",
        "automation_settings",
        1,
        &json!({ "from": previous, "to": mode }),
    )
    .await
    .map_err(ApiError::internal)?;
    status(pool, config).await
}

/// One outbox row in the admin table's shape: identifiers only, never the whole payload.
fn outbox_dto(row: &automation_repo::OutboxRow) -> OutboxEventDto {
    let payload: Value = serde_json::from_str(&row.payload).unwrap_or(Value::Null);
    let data = payload.get("data");
    let mut target = serde_json::Map::new();
    if let Some(data) = data.and_then(Value::as_object) {
        for key in [
            "story_id",
            "chapter_id",
            "report_id",
            "submission_revision",
            "chapter_revision",
            "subject_user_id",
        ] {
            if let Some(value) = data.get(key) {
                target.insert(key.to_owned(), value.clone());
            }
        }
    }
    OutboxEventDto {
        id: row.id.clone(),
        event_type: row.r#type.clone(),
        status: row.status.clone(),
        attempts: row.attempts,
        next_attempt_at: row.next_attempt_at.to_string(),
        last_error: row.last_error.clone(),
        created_at: row.created_at.to_string(),
        delivered_at: row.delivered_at.map(|value| value.to_string()),
        target,
    }
}

/// One page of the outbox, newest first, with the total the same filters match.
pub async fn list_outbox(
    pool: &MySqlPool,
    filters: &automation_repo::OutboxFilters,
    skip: u64,
    limit: u64,
) -> Result<(Vec<OutboxEventDto>, i64), ApiError> {
    let rows = automation_repo::outbox_events(pool, filters, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = automation_repo::outbox_count(pool, filters)
        .await
        .map_err(ApiError::internal)?;
    Ok((rows.iter().map(outbox_dto).collect(), total))
}

/// Put a failed or dead event back in the queue.
pub async fn requeue(
    pool: &MySqlPool,
    event_id: &str,
    actor_id: i64,
) -> Result<OutboxEventDto, ApiError> {
    let row = automation_repo::requeue(pool, event_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Outbound event"))?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "outbox_requeue",
        "outbound_event",
        0,
        &json!({ "event_id": event_id, "type": row.r#type }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(outbox_dto(&row))
}

/// Every service account with its key metadata — prefixes only, never a secret or a hash.
pub async fn service_accounts(pool: &MySqlPool) -> Result<Vec<ServiceAccountDto>, ApiError> {
    let accounts = account_repo::accounts_with_keys(pool, 0, 100)
        .await
        .map_err(ApiError::internal)?;
    Ok(accounts.iter().map(account_dto).collect())
}

/// Revoke one key of an account and answer the account as it now stands.
pub async fn revoke_service_key(
    pool: &MySqlPool,
    account_id: i64,
    key_id: i64,
    actor_id: i64,
) -> Result<ServiceAccountDto, ApiError> {
    let key = account_repo::revoke_key(pool, key_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Service key"))?;
    crate::repo::audit::create_actor(
        pool,
        Some(actor_id),
        Some(key.service_account_id),
        "service_key_revoke",
        "service_account",
        key.service_account_id,
        &json!({ "prefix": key.key_prefix, "source": "admin_api" }),
    )
    .await
    .map_err(ApiError::internal)?;
    let account = account_repo::account_with_keys(pool, account_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Service account"))?;
    Ok(account_dto(&account))
}

/// One account in the operator shape.
fn account_dto(account: &account_repo::AccountWithKeys) -> ServiceAccountDto {
    ServiceAccountDto {
        id: account.id,
        name: account.name.clone(),
        scopes: account.scopes.clone(),
        is_active: account.is_active,
        created_at: account.created_at.to_string(),
        keys: account
            .keys
            .iter()
            .map(|key| ServiceKeyDto {
                id: key.id,
                prefix: key.key_prefix.clone(),
                label: key.label.clone(),
                created_at: key.created_at.to_string(),
                last_used_at: key.last_used_at.map(|value| value.to_string()),
                last_used_ip: key.last_used_ip.clone(),
                expires_at: key.expires_at.map(|value| value.to_string()),
                revoked_at: key.revoked_at.map(|value| value.to_string()),
            })
            .collect(),
    }
}
