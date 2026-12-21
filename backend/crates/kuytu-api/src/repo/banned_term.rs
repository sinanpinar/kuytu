//! The `banned_terms` table: literal and regex terms a submission may not contain.

use chrono::NaiveDateTime;
use sqlx::FromRow;
use sqlx::MySqlPool;

/// One banned term.
#[derive(Debug, Clone, FromRow)]
pub struct BannedTermRow {
    pub id: i64,
    pub term: String,
    pub is_regex: bool,
    pub created_by_id: Option<i64>,
    pub created_at: NaiveDateTime,
}

/// Every term, for the content check.
pub async fn all_terms(pool: &MySqlPool) -> sqlx::Result<Vec<(String, bool)>> {
    sqlx::query_as("SELECT term, is_regex FROM banned_terms")
        .fetch_all(pool)
        .await
}

/// One page of terms, newest first.
pub async fn list_paged(
    pool: &MySqlPool,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<BannedTermRow>> {
    sqlx::query_as::<_, BannedTermRow>(
        "SELECT id, term, is_regex, created_by_id, created_at FROM banned_terms \
         ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
    )
    .bind(limit)
    .bind(skip)
    .fetch_all(pool)
    .await
}

/// How many terms exist — the list's "of N" (ADR-116).
///
/// The list takes no filter, so the count is the whole table; it still belongs beside the page
/// query rather than in the router.
pub async fn count(pool: &MySqlPool) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM banned_terms")
        .fetch_one(pool)
        .await
}

/// Insert a term and return the row.
pub async fn create(
    pool: &MySqlPool,
    term: &str,
    is_regex: bool,
    created_by_id: i64,
) -> sqlx::Result<BannedTermRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO banned_terms (term, is_regex, created_by_id, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(term)
    .bind(is_regex)
    .bind(if created_by_id == 0 {
        None
    } else {
        Some(created_by_id)
    })
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    by_id(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// One term by id.
pub async fn by_id(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<BannedTermRow>> {
    sqlx::query_as::<_, BannedTermRow>(
        "SELECT id, term, is_regex, created_by_id, created_at FROM banned_terms WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Delete a term.
pub async fn delete(pool: &MySqlPool, id: i64) -> sqlx::Result<u64> {
    let result = sqlx::query("DELETE FROM banned_terms WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}
