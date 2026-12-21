//! The `chapters` and `chapter_autosaves` tables.
//!
//! Writes are explicit functions rather than one generic `update(**kwargs)`: the Python repository
//! accepted arbitrary column names, which compiles in Python and is impossible to audit. Here the
//! caller fills [`ChapterChanges`], so an unknown column cannot reach the SQL.

use chrono::NaiveDateTime;
use sqlx::{MySql, MySqlPool, QueryBuilder};

use crate::model::chapter::{AutosaveRow, ChapterRow};

/// The columns a chapter edit may touch. `None` means "leave it as it is"; the inner `Option` of a
/// double option is the value itself, so `Some(None)` clears `content_warning`.
#[derive(Debug, Default)]
pub struct ChapterChanges {
    pub title: Option<String>,
    pub content: Option<String>,
    pub content_warning: Option<Option<String>>,
    pub ordering: Option<i64>,
    pub is_free: Option<bool>,
    pub price_coins: Option<i64>,
    pub word_count: Option<i64>,
    pub status: Option<String>,
    pub submitted_at: Option<Option<NaiveDateTime>>,
    pub published_at: Option<Option<NaiveDateTime>>,
    pub author_declaration_at: Option<Option<NaiveDateTime>>,
    pub rejected_at: Option<Option<NaiveDateTime>>,
    pub reject_reason: Option<Option<String>>,
    pub submission_revision: Option<i64>,
    pub deleted_at: Option<Option<NaiveDateTime>>,
}

impl ChapterChanges {
    /// True when nothing would be written, so a PATCH with an empty body is a read.
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.content.is_none()
            && self.content_warning.is_none()
            && self.ordering.is_none()
            && self.is_free.is_none()
            && self.price_coins.is_none()
            && self.word_count.is_none()
            && self.status.is_none()
            && self.submitted_at.is_none()
            && self.published_at.is_none()
            && self.author_declaration_at.is_none()
            && self.rejected_at.is_none()
            && self.reject_reason.is_none()
            && self.submission_revision.is_none()
            && self.deleted_at.is_none()
    }
}

/// One chapter by id (soft-deleted rows excluded).
pub async fn get_by_id(pool: &MySqlPool, chapter_id: i64) -> sqlx::Result<Option<ChapterRow>> {
    let sql = format!(
        "SELECT {} FROM chapters c{} WHERE c.id = ? AND c.deleted_at IS NULL",
        ChapterRow::COLUMNS,
        ChapterRow::CASE_JOIN
    );
    sqlx::query_as::<_, ChapterRow>(sqlx::AssertSqlSafe(sql))
        .bind(chapter_id)
        .fetch_optional(pool)
        .await
}

/// The chapter-list filters, shared by the page query and its `COUNT(*)` (ADR-119).
///
/// `visible_only` is the reader's table of contents (`published` and `pending_review`, the two
/// states the service renders); the author and staff see every live chapter. Filtering **in SQL**
/// rather than after the page is the point: a draft used to consume a `LIMIT` slot and leave the
/// reader's page one row short, with the boundary shifted and a row repeated on the next page.
#[derive(Debug, Default, Clone, Copy)]
pub struct ChapterFilters {
    pub story_id: i64,
    pub visible_only: bool,
}

/// Append the shared `WHERE` clauses for a chapter query.
fn push_chapter_filters(builder: &mut QueryBuilder<MySql>, filters: &ChapterFilters) {
    builder.push(" WHERE c.story_id = ");
    builder.push_bind(filters.story_id);
    builder.push(" AND c.deleted_at IS NULL");
    if filters.visible_only {
        builder.push(" AND c.status IN ('published', 'pending_review')");
    }
}

/// The chapters of a story in reading order.
pub async fn list_by_story(
    pool: &MySqlPool,
    filters: &ChapterFilters,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<ChapterRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(format!(
        "SELECT {} FROM chapters c{}",
        ChapterRow::COLUMNS,
        ChapterRow::CASE_JOIN
    ));
    push_chapter_filters(&mut builder, filters);
    builder.push(" ORDER BY c.ordering ASC, c.id ASC LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<ChapterRow>().fetch_all(pool).await
}

/// How many chapters the same filter matches — the table of contents' "of N" (ADR-119).
pub async fn count_by_filters(pool: &MySqlPool, filters: &ChapterFilters) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("SELECT COUNT(*) FROM chapters c");
    push_chapter_filters(&mut builder, filters);
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// Live chapters of a story (the count a submission needs).
pub async fn count_by_story(pool: &MySqlPool, story_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM chapters WHERE story_id = ? AND deleted_at IS NULL",
    )
    .bind(story_id)
    .fetch_one(pool)
    .await
}

/// Total words over every live chapter.
pub async fn sum_word_count(pool: &MySqlPool, story_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(
        "SELECT CAST(COALESCE(SUM(word_count), 0) AS SIGNED) FROM chapters \
         WHERE story_id = ? AND deleted_at IS NULL",
    )
    .bind(story_id)
    .fetch_one(pool)
    .await
}

/// Total words over the *published* chapters — the public counter.
pub async fn sum_published_word_count(pool: &MySqlPool, story_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(
        "SELECT CAST(COALESCE(SUM(word_count), 0) AS SIGNED) FROM chapters \
         WHERE story_id = ? AND deleted_at IS NULL AND status = 'published'",
    )
    .bind(story_id)
    .fetch_one(pool)
    .await
}

/// The next `ordering` value; `max + 1`, so a new chapter always lands at the end.
pub async fn next_ordering(pool: &MySqlPool, story_id: i64) -> sqlx::Result<i64> {
    let max = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT MAX(ordering) FROM chapters WHERE story_id = ?",
    )
    .bind(story_id)
    .fetch_one(pool)
    .await?;
    Ok(max.unwrap_or(0) + 1)
}

/// Soft-delete every live chapter of a story (the story-deletion cascade).
pub async fn soft_delete_by_story(
    pool: &MySqlPool,
    story_id: i64,
    at: NaiveDateTime,
) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "UPDATE chapters SET deleted_at = ?, updated_at = ? \
         WHERE story_id = ? AND deleted_at IS NULL",
    )
    .bind(at)
    .bind(at)
    .bind(story_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Publish every chapter that is not live yet — a story-level approval covers drafts, pending
/// chapters and chapters hidden by an earlier unpublish.
pub async fn publish_by_story(
    pool: &MySqlPool,
    story_id: i64,
    at: NaiveDateTime,
) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "UPDATE chapters SET status = 'published', published_at = ?, updated_at = ? \
         WHERE story_id = ? AND deleted_at IS NULL \
         AND status IN ('draft', 'pending_review', 'unpublished')",
    )
    .bind(at)
    .bind(at)
    .bind(story_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Insert a chapter and give it a case row, in one transaction.
///
/// The case row is not optional: `/moderation/queue` joins `moderation_cases`, so a chapter without
/// one is invisible in the queue rather than merely missing a badge (ADR-047).
#[allow(clippy::too_many_arguments)]
pub async fn create(
    pool: &MySqlPool,
    story_id: i64,
    title: &str,
    content: &str,
    content_warning: Option<&str>,
    ordering: i64,
    is_free: bool,
    price_coins: i64,
    word_count: i64,
) -> sqlx::Result<ChapterRow> {
    let now = chrono::Utc::now().naive_utc();
    let mut tx = pool.begin().await?;
    let result = sqlx::query(
        "INSERT INTO chapters (story_id, title, content, content_warning, ordering, word_count, \
         status, is_free, price_coins, submission_revision, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, 'draft', ?, ?, 1, ?, ?)",
    )
    .bind(story_id)
    .bind(title)
    .bind(content)
    .bind(content_warning)
    .bind(ordering)
    .bind(word_count)
    .bind(is_free)
    .bind(price_coins)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    let chapter_id = result.last_insert_id() as i64;
    crate::repo::case::ensure(&mut tx, "chapter", chapter_id).await?;
    tx.commit().await?;
    get_by_id(pool, chapter_id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// Apply a change set; `None` when the chapter does not exist (or is deleted).
///
/// Every SQL fragment below is a literal; only the values are bound. `set!` copies a value,
/// `set_opt!` writes the inner `Option` (so `Some(None)` clears a nullable column).
pub async fn update(
    pool: &MySqlPool,
    chapter_id: i64,
    changes: &ChapterChanges,
) -> sqlx::Result<Option<ChapterRow>> {
    if changes.is_empty() {
        return get_by_id(pool, chapter_id).await;
    }
    let mut builder: sqlx::QueryBuilder<sqlx::MySql> =
        sqlx::QueryBuilder::new("UPDATE chapters SET ");
    let mut separated = builder.separated(", ");

    macro_rules! set {
        ($field:expr, $column:literal) => {
            if let Some(value) = $field.as_ref() {
                separated.push(concat!($column, " = "));
                separated.push_bind_unseparated(value.clone());
            }
        };
    }
    set!(changes.title, "title");
    set!(changes.content, "content");
    set!(changes.content_warning, "content_warning");
    set!(changes.ordering, "ordering");
    set!(changes.is_free, "is_free");
    set!(changes.price_coins, "price_coins");
    set!(changes.word_count, "word_count");
    set!(changes.status, "status");
    set!(changes.submitted_at, "submitted_at");
    set!(changes.published_at, "published_at");
    set!(changes.author_declaration_at, "author_declaration_at");
    set!(changes.rejected_at, "rejected_at");
    set!(changes.reject_reason, "reject_reason");
    set!(changes.submission_revision, "submission_revision");
    set!(changes.deleted_at, "deleted_at");
    separated.push_unseparated(", updated_at = ");
    separated.push_bind_unseparated(chrono::Utc::now().naive_utc());
    builder.push(" WHERE id = ");
    builder.push_bind(chapter_id);
    builder.build().execute(pool).await?;
    get_by_id(pool, chapter_id).await
}

/// The autosave row of a chapter, or `None` when the author has not saved a draft yet.
pub async fn autosave_get(pool: &MySqlPool, chapter_id: i64) -> sqlx::Result<Option<AutosaveRow>> {
    sqlx::query_as::<_, AutosaveRow>(
        "SELECT chapter_id, content, version, updated_at FROM chapter_autosaves \
         WHERE chapter_id = ? ORDER BY version DESC LIMIT 1",
    )
    .bind(chapter_id)
    .fetch_optional(pool)
    .await
}

/// Store an autosave, bumping the version.
///
/// `chapter_autosaves` has a plain index on `chapter_id`, not a unique key, so this reads the
/// current row first and then updates or inserts. A second save overwrites the first and bumps
/// `version`, which is how the editor detects a stale tab.
pub async fn autosave_save(
    pool: &MySqlPool,
    chapter_id: i64,
    content: &str,
) -> sqlx::Result<AutosaveRow> {
    let now = chrono::Utc::now().naive_utc();
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM chapter_autosaves WHERE chapter_id = ? ORDER BY version DESC LIMIT 1",
    )
    .bind(chapter_id)
    .fetch_optional(pool)
    .await?;

    match existing {
        Some(id) => {
            sqlx::query(
                "UPDATE chapter_autosaves SET content = ?, version = version + 1, updated_at = ?                  WHERE id = ?",
            )
            .bind(content)
            .bind(now)
            .bind(id)
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query(
                "INSERT INTO chapter_autosaves (chapter_id, content, version, created_at,                  updated_at) VALUES (?, ?, 1, ?, ?)",
            )
            .bind(chapter_id)
            .bind(content)
            .bind(now)
            .bind(now)
            .execute(pool)
            .await?;
        }
    }
    autosave_get(pool, chapter_id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}
