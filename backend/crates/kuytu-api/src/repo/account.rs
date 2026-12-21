//! The account self-service queries: the export sections and the deletion marks.
//!
//! Scope rule (ADR-030): a row is exported when the reader **owns** it. Another person's address,
//! session or moderation note never appears, even inside a record the reader is part of.

use sqlx::MySqlPool;

/// A safety valve: an extreme history is truncated, never silently dropped.
pub const MAX_ROWS: i64 = 5_000;

/// One of the reader's own stories, with its category and tag names.
#[derive(Debug, Clone)]
pub struct ExportedStory {
    pub id: i64,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub word_count: i64,
    pub is_ai_generated: bool,
    pub published_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub categories: Vec<String>,
    pub tags: Vec<String>,
    pub chapters: Vec<ExportedChapter>,
}

/// One chapter of an exported story.
#[derive(Debug, Clone)]
pub struct ExportedChapter {
    pub id: i64,
    pub story_id: i64,
    pub title: String,
    pub ordering: i64,
    pub status: String,
    pub word_count: i64,
    pub is_free: bool,
    pub price_coins: i64,
    pub published_at: Option<String>,
    pub created_at: String,
}

/// One of the reader's own comments.
#[derive(Debug, Clone)]
pub struct ExportedComment {
    pub id: i64,
    pub story_id: i64,
    pub story_title: Option<String>,
    pub chapter_id: i64,
    pub body: String,
    pub created_at: String,
}

/// Everything the reader marked, followed or read — ids only.
#[derive(Debug, Clone)]
pub struct ExportedEngagement {
    pub liked_story_ids: Vec<i64>,
    pub favorite_story_ids: Vec<i64>,
    pub followed_author_ids: Vec<i64>,
    pub reading_progress: Vec<serde_json::Value>,
    pub unlocks: Vec<serde_json::Value>,
    pub tips_sent: Vec<serde_json::Value>,
}

/// The money half of the export.
#[derive(Debug, Clone)]
pub struct ExportedMoney {
    pub balance: i64,
    pub transactions: Vec<serde_json::Value>,
    pub orders: Vec<serde_json::Value>,
    pub subscriptions: Vec<serde_json::Value>,
    pub earnings: Vec<serde_json::Value>,
}

/// One notification addressed to the reader.
#[derive(Debug, Clone)]
pub struct ExportedNotification {
    pub id: i64,
    pub r#type: String,
    pub story_id: Option<i64>,
    pub chapter_id: Option<i64>,
    pub is_read: bool,
    pub created_at: String,
}

// ── Sections ───────────────────────────────────────────────────────────────

/// The reader's stories with their chapters and record names, in one pass each.
pub async fn stories(pool: &MySqlPool, user_id: i64) -> sqlx::Result<Vec<ExportedStory>> {
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            String,
            Option<String>,
            String,
            i64,
            bool,
            Option<chrono::NaiveDateTime>,
            chrono::NaiveDateTime,
            chrono::NaiveDateTime,
        ),
    >(
        "SELECT id, title, description, status, word_count, is_ai_generated, \
         published_at, created_at, updated_at FROM stories \
         WHERE author_id = ? AND deleted_at IS NULL ORDER BY id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<i64> = rows.iter().map(|row| row.0).collect();

    let mut chapters: Vec<ExportedChapter> = Vec::new();
    let mut builder = sqlx::QueryBuilder::<sqlx::MySql>::new(
        "SELECT id, story_id, title, ordering, status, word_count, is_free, price_coins, \
         published_at, created_at FROM chapters \
         WHERE deleted_at IS NULL AND story_id IN (",
    );
    {
        let mut separated = builder.separated(", ");
        for id in &ids {
            separated.push_bind(*id);
        }
    }
    builder.push(") ORDER BY story_id ASC, ordering ASC LIMIT ");
    builder.push_bind(MAX_ROWS);
    let chapter_rows = builder
        .build_query_as::<(
            i64,
            i64,
            String,
            i64,
            String,
            i64,
            bool,
            i64,
            Option<chrono::NaiveDateTime>,
            chrono::NaiveDateTime,
        )>()
        .fetch_all(pool)
        .await?;
    for row in chapter_rows {
        chapters.push(ExportedChapter {
            id: row.0,
            story_id: row.1,
            title: row.2,
            ordering: row.3,
            status: row.4,
            word_count: row.5,
            is_free: row.6,
            price_coins: row.7,
            published_at: row.8.map(|value| value.to_string()),
            created_at: row.9.to_string(),
        });
    }

    let categories = names(pool, &ids, "category").await?;
    let tags = names(pool, &ids, "tag").await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let chapter_list = chapters
                .iter()
                .filter(|chapter| chapter.story_id == row.0)
                .cloned()
                .collect();
            ExportedStory {
                id: row.0,
                title: row.1,
                description: row.2,
                status: row.3,
                word_count: row.4,
                is_ai_generated: row.5,
                published_at: row.6.map(|value| value.to_string()),
                created_at: row.7.to_string(),
                updated_at: row.8.to_string(),
                categories: categories.get(&row.0).cloned().unwrap_or_default(),
                tags: tags.get(&row.0).cloned().unwrap_or_default(),
                chapters: chapter_list,
            }
        })
        .collect())
}

/// Category or tag names per story.
async fn names(
    pool: &MySqlPool,
    story_ids: &[i64],
    table: &str,
) -> sqlx::Result<std::collections::HashMap<i64, Vec<String>>> {
    let (link, column, reference) = if table == "category" {
        ("story_categories", "category_id", "categories")
    } else {
        ("story_tags", "tag_id", "tags")
    };
    let sql = format!(
        "SELECT sc.story_id, r.name FROM {link} sc JOIN {reference} r ON r.id = sc.{column} \
         WHERE sc.story_id IN ("
    );
    let mut builder = sqlx::QueryBuilder::<sqlx::MySql>::new(sql);
    {
        let mut separated = builder.separated(", ");
        for id in story_ids {
            separated.push_bind(*id);
        }
    }
    builder.push(")");
    let rows = builder
        .build_query_as::<(i64, String)>()
        .fetch_all(pool)
        .await?;
    let mut grouped: std::collections::HashMap<i64, Vec<String>> = Default::default();
    for (story_id, name) in rows {
        grouped.entry(story_id).or_default().push(name);
    }
    Ok(grouped)
}

/// The reader's own comments.
pub async fn comments(pool: &MySqlPool, user_id: i64) -> sqlx::Result<Vec<ExportedComment>> {
    let rows = sqlx::query_as::<_, (i64, i64, Option<String>, i64, String, chrono::NaiveDateTime)>(
        "SELECT c.id, c.story_id, s.title, c.chapter_id, c.content, c.created_at \
         FROM comments c LEFT JOIN stories s ON s.id = c.story_id \
         WHERE c.author_id = ? AND c.deleted_at IS NULL ORDER BY c.id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| ExportedComment {
            id: row.0,
            story_id: row.1,
            story_title: row.2,
            chapter_id: row.3,
            body: row.4,
            created_at: row.5.to_string(),
        })
        .collect())
}

/// Liked/favourite/followed ids plus reading progress, unlocks and tips sent.
pub async fn engagement(pool: &MySqlPool, user_id: i64) -> sqlx::Result<ExportedEngagement> {
    let liked: Vec<i64> = sqlx::query_scalar(
        "SELECT story_id FROM story_likes WHERE user_id = ? ORDER BY story_id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    let favorites: Vec<i64> = sqlx::query_scalar(
        "SELECT story_id FROM story_favorites WHERE user_id = ? ORDER BY story_id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    let follows: Vec<i64> = sqlx::query_scalar(
        "SELECT following_id FROM author_follows WHERE follower_id = ? \
         ORDER BY following_id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    let progress = sqlx::query_as::<_, (i64, i64, String, chrono::NaiveDateTime)>(
        "SELECT story_id, chapter_id, position, updated_at FROM reading_progress \
         WHERE user_id = ? ORDER BY id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    let unlocks = sqlx::query_as::<_, (i64, chrono::NaiveDateTime)>(
        "SELECT chapter_id, created_at FROM chapter_unlocks WHERE user_id = ? \
         ORDER BY id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    let tips = sqlx::query_as::<_, (i64, Option<String>, chrono::NaiveDateTime)>(
        "SELECT amount, message, created_at FROM tips WHERE from_user_id = ? \
         ORDER BY id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;

    Ok(ExportedEngagement {
        liked_story_ids: liked,
        favorite_story_ids: favorites,
        followed_author_ids: follows,
        reading_progress: progress
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "story_id": row.0,
                    "chapter_id": row.1,
                    "position": row.2,
                    "updated_at": row.3.to_string(),
                })
            })
            .collect(),
        unlocks: unlocks
            .into_iter()
            .map(|row| serde_json::json!({"chapter_id": row.0, "created_at": row.1.to_string()}))
            .collect(),
        tips_sent: tips
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "amount": row.0,
                    "message": row.1,
                    "created_at": row.2.to_string(),
                })
            })
            .collect(),
    })
}

/// The wallet, its ledger, the orders, the subscriptions and the earnings.
pub async fn money(pool: &MySqlPool, user_id: i64) -> sqlx::Result<ExportedMoney> {
    let balance = crate::repo::wallet::balance(pool, user_id).await?;
    let transactions = sqlx::query_as::<
        _,
        (
            i64,
            Option<i64>,
            String,
            Option<String>,
            Option<i64>,
            chrono::NaiveDateTime,
        ),
    >(
        "SELECT amount, balance_after, type, reference_type, reference_id, created_at \
         FROM coin_transactions WHERE user_id = ? ORDER BY id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    let orders = sqlx::query_as::<
        _,
        (
            i64,
            String,
            String,
            String,
            String,
            i64,
            String,
            chrono::NaiveDateTime,
        ),
    >(
        "SELECT id, order_type, status, CAST(amount AS CHAR) AS amount, currency, coins, provider, \
         created_at FROM orders WHERE user_id = ? ORDER BY id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    let subscriptions = sqlx::query_as::<
        _,
        (
            i64,
            i64,
            String,
            chrono::NaiveDateTime,
            chrono::NaiveDateTime,
            bool,
        ),
    >(
        "SELECT id, plan_id, status, current_period_start, current_period_end, cancel_at_period_end \
         FROM user_subscriptions WHERE user_id = ? ORDER BY id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    let earnings = sqlx::query_as::<
        _,
        (
            i64,
            i64,
            String,
            Option<chrono::NaiveDateTime>,
            chrono::NaiveDateTime,
        ),
    >(
        "SELECT id, amount, status, available_at, created_at FROM author_earnings \
         WHERE user_id = ? ORDER BY id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;

    Ok(ExportedMoney {
        balance,
        transactions: transactions
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "amount": row.0,
                    "balance_after": row.1,
                    "type": row.2,
                    "reference_type": row.3,
                    "reference_id": row.4,
                    "created_at": row.5.to_string(),
                })
            })
            .collect(),
        orders: orders
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "id": row.0,
                    "order_type": row.1,
                    "status": row.2,
                    "amount": row.3,
                    "currency": row.4,
                    "coins": row.5,
                    "provider": row.6,
                    "created_at": row.7.to_string(),
                })
            })
            .collect(),
        subscriptions: subscriptions
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "id": row.0,
                    "plan_id": row.1,
                    "status": row.2,
                    "starts_at": row.3.to_string(),
                    "ends_at": row.4.to_string(),
                    "cancel_at_period_end": row.5,
                })
            })
            .collect(),
        earnings: earnings
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "id": row.0,
                    "amount": row.1,
                    "status": row.2,
                    "available_at": row.3.map(|value| value.to_string()),
                    "created_at": row.4.to_string(),
                })
            })
            .collect(),
    })
}

/// Every notification addressed to the reader.
pub async fn notifications(
    pool: &MySqlPool,
    user_id: i64,
) -> sqlx::Result<Vec<ExportedNotification>> {
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            String,
            Option<i64>,
            Option<i64>,
            bool,
            chrono::NaiveDateTime,
        ),
    >(
        "SELECT id, type, story_id, chapter_id, is_read, created_at FROM notifications \
         WHERE user_id = ? ORDER BY id ASC LIMIT ?",
    )
    .bind(user_id)
    .bind(MAX_ROWS)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| ExportedNotification {
            id: row.0,
            r#type: row.1,
            story_id: row.2,
            chapter_id: row.3,
            is_read: row.4,
            created_at: row.5.to_string(),
        })
        .collect())
}

/// Mark the account deleted: inactive, soft-deleted, and its published stories taken down.
pub async fn mark_deleted(pool: &MySqlPool, user_id: i64) -> sqlx::Result<()> {
    let now = chrono::Utc::now().naive_utc();
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE users SET deleted_at = ?, is_active = 0, updated_at = ? WHERE id = ?")
        .bind(now)
        .bind(now)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    // A deleted account's stories leave the catalog entirely: unpublished *and* soft-deleted, so
    // the public shelf, the author page and the export all agree they are gone.
    sqlx::query(
        "UPDATE stories SET status = 'unpublished', deleted_at = ?, updated_at = ? \
         WHERE author_id = ? AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(now)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE chapters SET deleted_at = ?, updated_at = ? WHERE deleted_at IS NULL \
         AND story_id IN (SELECT id FROM stories WHERE author_id = ?)",
    )
    .bind(now)
    .bind(now)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

// ── The finaliser's half (ADR-030) ─────────────────────────────────────────

/// One account whose deletion grace window has closed.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct DueAccount {
    pub id: i64,
}

/// Accounts whose deletion window closed, oldest first.
pub async fn due_deletions(
    pool: &MySqlPool,
    cutoff: chrono::NaiveDateTime,
    limit: u32,
) -> sqlx::Result<Vec<DueAccount>> {
    sqlx::query_as::<_, DueAccount>(
        "SELECT id FROM users WHERE deleted_at IS NOT NULL AND deleted_at <= ? \
         ORDER BY deleted_at ASC, id ASC LIMIT ?",
    )
    .bind(cutoff)
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// True when a `RESTRICT` reference or the ledger holds a row for this account.
///
/// Such an account can never be hard-deleted — the books need the row — so it is anonymised
/// instead. The five checks are exactly the ones the Python sweep used.
pub async fn has_financial_history(pool: &MySqlPool, user_id: i64) -> sqlx::Result<bool> {
    for statement in [
        "SELECT 1 FROM user_wallets WHERE user_id = ? LIMIT 1",
        "SELECT 1 FROM coin_transactions WHERE user_id = ? LIMIT 1",
        "SELECT 1 FROM orders WHERE user_id = ? LIMIT 1",
        "SELECT 1 FROM author_earnings WHERE user_id = ? LIMIT 1",
        "SELECT 1 FROM tips WHERE from_user_id = ? OR to_user_id = ? LIMIT 1",
    ] {
        let mut query = sqlx::query_scalar::<_, i64>(statement).bind(user_id);
        if statement.contains("to_user_id") {
            query = query.bind(user_id);
        }
        if query.fetch_optional(pool).await?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Replace every identifying field. The row and the ledger stay for the books.
pub async fn anonymise(pool: &MySqlPool, user_id: i64) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE users SET email = ?, username = ?, display_name = NULL, biography = NULL, \
         is_active = 0, updated_at = ? WHERE id = ?",
    )
    .bind(format!("deleted+{user_id}@invalid.local"))
    .bind(format!("deleted_{user_id}"))
    .bind(chrono::Utc::now().naive_utc())
    .bind(user_id)
    .execute(pool)
    .await
    .map(|_| ())
}

/// Hard-delete an account that owns nothing the books need, together with its own rows.
///
/// The order is the foreign-key order and the whole thing runs in one transaction: a partial
/// delete would leave an orphan. Columns that merely *name* the account are nulled rather than
/// deleted — an action somebody took is history, but its actor may stop existing.
///
/// The caller must have checked [`has_financial_history`] first; the `RESTRICT` foreign keys are
/// the backstop that turns a mistake into a rollback instead of lost books.
pub async fn purge(pool: &MySqlPool, user_id: i64) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;

    // ── Rows the account owns outright ──────────────────────────────────
    for statement in [
        "DELETE FROM notifications WHERE user_id = ? OR actor_id = ?",
        "DELETE FROM reading_progress WHERE user_id = ?",
        "DELETE FROM story_likes WHERE user_id = ?",
        "DELETE FROM story_favorites WHERE user_id = ?",
        "DELETE FROM author_follows WHERE follower_id = ? OR following_id = ?",
        "DELETE FROM user_blocklist WHERE blocker_id = ? OR blocked_id = ?",
        "DELETE FROM ai_story_jobs WHERE user_id = ?",
        // `reports` is one table since ADR-046, so a reader's own reports go in one statement.
        "DELETE FROM reports WHERE reporter_id = ? AND kind IN ('content', 'error')",
        // A copyright notice is a legal record: it is detached from the account instead of deleted,
        // which the `ck_reports_reporter_anonymous` constraint allows on exactly that kind (F-96).
        "UPDATE reports SET reporter_id = NULL WHERE reporter_id = ? AND kind = 'copyright'",
    ] {
        let mut query = sqlx::query(statement).bind(user_id);
        if statement.matches('?').count() > 1 {
            query = query.bind(user_id);
        }
        query.execute(&mut *tx).await?;
    }

    // ── The account's own content ───────────────────────────────────────
    sqlx::query(
        "DELETE FROM comments WHERE author_id = ? OR story_id IN \
         (SELECT id FROM stories WHERE author_id = ?)",
    )
    .bind(user_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM chapter_autosaves WHERE chapter_id IN \
         (SELECT c.id FROM chapters c JOIN stories s ON s.id = c.story_id WHERE s.author_id = ?)",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM chapters WHERE story_id IN (SELECT id FROM stories WHERE author_id = ?)",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    for table in ["story_categories", "story_tags"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE story_id IN (SELECT id FROM stories WHERE author_id = ?)"
        )))
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("DELETE FROM stories WHERE author_id = ?")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    // ── Columns that only point at the account ──────────────────────────
    //
    // A moderation decision is history; its actor may stop existing. The case columns live on
    // `moderation_cases` since ADR-046. An earlier version of this list named three per-kind report
    // tables and per-row `assigned_to_id` columns that no longer exist, so **every** purge failed
    // with "table doesn't exist" and a reader with no financial history was never finalised (F-97).
    for statement in [
        "UPDATE audit_log SET actor_id = NULL WHERE actor_id = ?",
        "UPDATE moderation_reviews SET actor_user_id = NULL WHERE actor_user_id = ?",
        "UPDATE moderation_notes SET author_user_id = NULL WHERE author_user_id = ?",
        "UPDATE moderation_cases SET assigned_to_id = NULL WHERE assigned_to_id = ?",
        "UPDATE moderation_cases SET resolved_by_id = NULL WHERE resolved_by_id = ?",
        "UPDATE payout_requests SET processed_by_id = NULL WHERE processed_by_id = ?",
        "UPDATE banned_terms SET created_by_id = NULL WHERE created_by_id = ?",
        "UPDATE users SET banned_by_id = NULL WHERE banned_by_id = ?",
        "UPDATE ai_generation_settings SET updated_by_id = NULL WHERE updated_by_id = ?",
        "UPDATE ai_story_generation_prices SET updated_by_id = NULL WHERE updated_by_id = ?",
    ] {
        sqlx::query(statement)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
    }

    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await
}
