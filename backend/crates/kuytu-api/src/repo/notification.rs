//! The `notifications` table.
//!
//! A notification is written in the same transaction as the change that caused it, so a rolled-back
//! request never tells an author about something that did not happen.

use serde_json::Value;
use sqlx::{MySql, MySqlPool, Transaction};

/// Insert one notification for `user_id`, in a transaction of its own.
pub async fn create(
    pool: &MySqlPool,
    user_id: i64,
    kind: &str,
    story_id: Option<i64>,
    chapter_id: Option<i64>,
    payload: &Value,
) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    create_in_tx(&mut tx, user_id, kind, story_id, chapter_id, payload).await?;
    tx.commit().await
}

/// Insert one notification for `user_id` inside the caller's transaction.
///
/// A money movement puts its notification in the same commit: a request that rolls back must not
/// leave an author told about a purchase that never happened.
pub async fn create_in_tx(
    tx: &mut Transaction<'_, MySql>,
    user_id: i64,
    kind: &str,
    story_id: Option<i64>,
    chapter_id: Option<i64>,
    payload: &Value,
) -> sqlx::Result<()> {
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO notifications (user_id, type, story_id, chapter_id, payload, is_read, \
         created_at, updated_at) VALUES (?, ?, ?, ?, ?, 0, ?, ?)",
    )
    .bind(user_id)
    .bind(kind)
    .bind(story_id)
    .bind(chapter_id)
    .bind(serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_owned()))
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await
    .map(|_| ())
}
