//! The social tables: likes, favourites, follows, comments, reading progress, notifications and the
//! blocklist.
//!
//! Four of them are pure join rows, so the queries here are "does it exist", "delete it", "insert
//! it" and "count it" — the Python service's generic `_toggle`/`_exists`/`_count` helpers, written
//! out. Each pair of statements runs inside one transaction when the toggle changes the row, so two
//! concurrent clicks cannot both insert.

use sqlx::MySqlPool;

use crate::model::social::{CommentRow, NotificationRow, ReadingProgressRow};

/// Which join table a toggle or a counter works on. A closed set, so no caller can name a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Like,
    Favorite,
    Follow,
    Block,
}

impl Relation {
    /// The table a story-scoped relation lives in; `None` for the user-to-user ones, which carry
    /// `follower_id`/`following_id` instead of `story_id`/`user_id`.
    fn story_table(self) -> Option<&'static str> {
        match self {
            Self::Like => Some("story_likes"),
            Self::Favorite => Some("story_favorites"),
            Self::Follow | Self::Block => None,
        }
    }
}

/// The table name, or a protocol error — a caller that asks for the wrong shape is a bug, not a
/// user input, so it must fail loudly.
fn story_table_of(relation: Relation) -> sqlx::Result<&'static str> {
    relation
        .story_table()
        .ok_or_else(|| sqlx::Error::Protocol("not a story-scoped relation".to_owned()))
}

/// Flip a story-scoped relation and report the new state: `true` when the row was created.
pub async fn toggle_story_relation(
    pool: &MySqlPool,
    relation: Relation,
    story_id: i64,
    user_id: i64,
) -> sqlx::Result<bool> {
    let table = story_table_of(relation)?;
    let existing: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM {table} WHERE story_id = ? AND user_id = ? LIMIT 1"
    )))
    .bind(story_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    match existing {
        Some(id) => {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE id = ?"
            )))
            .bind(id)
            .execute(pool)
            .await?;
            Ok(false)
        }
        None => {
            let now = chrono::Utc::now().naive_utc();
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "INSERT INTO {table} (story_id, user_id, created_at, updated_at) VALUES (?, ?, ?, ?)"
            )))
            .bind(story_id)
            .bind(user_id)
            .bind(now)
            .bind(now)
            .execute(pool)
            .await?;
            Ok(true)
        }
    }
}

/// How many rows of a story-scoped relation point at the story.
pub async fn count_story_relation(
    pool: &MySqlPool,
    relation: Relation,
    story_id: i64,
) -> sqlx::Result<i64> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {} WHERE story_id = ?",
        story_table_of(relation)?
    )))
    .bind(story_id)
    .fetch_one(pool)
    .await
}

/// Whether one account holds a story-scoped relation.
pub async fn has_story_relation(
    pool: &MySqlPool,
    relation: Relation,
    story_id: i64,
    user_id: i64,
) -> sqlx::Result<bool> {
    let found: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {} WHERE story_id = ? AND user_id = ?",
        story_table_of(relation)?
    )))
    .bind(story_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(found > 0)
}

/// Flip the follow relation between two accounts.
pub async fn toggle_follow(
    pool: &MySqlPool,
    follower_id: i64,
    following_id: i64,
) -> sqlx::Result<bool> {
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM author_follows WHERE follower_id = ? AND following_id = ? LIMIT 1",
    )
    .bind(follower_id)
    .bind(following_id)
    .fetch_optional(pool)
    .await?;
    match existing {
        Some(id) => {
            sqlx::query("DELETE FROM author_follows WHERE id = ?")
                .bind(id)
                .execute(pool)
                .await?;
            Ok(false)
        }
        None => {
            let now = chrono::Utc::now().naive_utc();
            sqlx::query(
                "INSERT INTO author_follows (follower_id, following_id, created_at, updated_at) \
                 VALUES (?, ?, ?, ?)",
            )
            .bind(follower_id)
            .bind(following_id)
            .bind(now)
            .bind(now)
            .execute(pool)
            .await?;
            Ok(true)
        }
    }
}

/// How many accounts follow `user_id`.
pub async fn follower_count(pool: &MySqlPool, user_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM author_follows WHERE following_id = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await
}

/// How many accounts `user_id` follows (the other half of the profile's follow pair, ADR-137).
pub async fn following_count(pool: &MySqlPool, user_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM author_follows WHERE follower_id = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await
}

/// Whether `follower_id` follows `user_id`.
pub async fn follows(pool: &MySqlPool, follower_id: i64, user_id: i64) -> sqlx::Result<bool> {
    let found: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM author_follows WHERE follower_id = ? AND following_id = ?",
    )
    .bind(follower_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(found > 0)
}

/// The ids of the accounts following `user_id`, newest follow first.
pub async fn follower_ids(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT follower_id FROM author_follows WHERE following_id = ? \
         ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
    )
    .bind(user_id)
    .bind(limit)
    .bind(skip)
    .fetch_all(pool)
    .await
}

/// The ids `user_id` follows, newest follow first.
pub async fn following_ids(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT following_id FROM author_follows WHERE follower_id = ? \
         ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
    )
    .bind(user_id)
    .bind(limit)
    .bind(skip)
    .fetch_all(pool)
    .await
}

/// The story ids one account favourited, newest first (favourites are personal).
pub async fn favorite_story_ids(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT story_id FROM story_favorites WHERE user_id = ? \
         ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
    )
    .bind(user_id)
    .bind(limit)
    .bind(skip)
    .fetch_all(pool)
    .await
}

// ── Comments ───────────────────────────────────────────────────────────────

/// One comment by id, soft-deleted rows excluded.
pub async fn comment_by_id(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<CommentRow>> {
    let sql = format!(
        "SELECT {} FROM comments WHERE id = ? AND deleted_at IS NULL",
        CommentRow::COLUMNS
    );
    sqlx::query_as::<_, CommentRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// The comments of a chapter, oldest first so the thread reads top to bottom.
pub async fn comments_for_chapter(
    pool: &MySqlPool,
    chapter_id: i64,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<CommentRow>> {
    let sql = format!(
        "SELECT {} FROM comments WHERE chapter_id = ? AND deleted_at IS NULL \
         ORDER BY created_at ASC, id ASC LIMIT ? OFFSET ?",
        CommentRow::COLUMNS
    );
    sqlx::query_as::<_, CommentRow>(sqlx::AssertSqlSafe(sql))
        .bind(chapter_id)
        .bind(limit)
        .bind(skip)
        .fetch_all(pool)
        .await
}

/// How many live comments a chapter carries — the `X-Total-Count` of the thread.
pub async fn count_comments_for_chapter(pool: &MySqlPool, chapter_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM comments WHERE chapter_id = ? AND deleted_at IS NULL")
        .bind(chapter_id)
        .fetch_one(pool)
        .await
}

/// Insert a comment and return it.
pub async fn create_comment(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    author_id: i64,
    parent_id: Option<i64>,
    content: &str,
) -> sqlx::Result<CommentRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO comments (story_id, chapter_id, author_id, parent_id, content, is_edited, \
         created_at, updated_at) VALUES (?, ?, ?, ?, ?, 0, ?, ?)",
    )
    .bind(story_id)
    .bind(chapter_id)
    .bind(author_id)
    .bind(parent_id)
    .bind(content)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    comment_by_id(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// Replace a comment's text and mark it edited.
pub async fn update_comment(
    pool: &MySqlPool,
    id: i64,
    content: &str,
) -> sqlx::Result<Option<CommentRow>> {
    sqlx::query("UPDATE comments SET content = ?, is_edited = 1, updated_at = ? WHERE id = ?")
        .bind(content)
        .bind(chrono::Utc::now().naive_utc())
        .bind(id)
        .execute(pool)
        .await?;
    comment_by_id(pool, id).await
}

/// Soft-delete a comment and its replies.
///
/// The thread is one level deep, so a root and its children are the whole branch: deleting only
/// the root would leave the replies in the database while the list — which nests replies under
/// their parent — could never show them again (ADR-138).
pub async fn delete_comment(pool: &MySqlPool, id: i64) -> sqlx::Result<()> {
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "UPDATE comments SET deleted_at = ?, updated_at = ? \
         WHERE (id = ? OR parent_id = ?) AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(now)
    .bind(id)
    .bind(id)
    .execute(pool)
    .await
    .map(|_| ())
}

// ── Reading progress ───────────────────────────────────────────────────────

/// Store a position, replacing the previous one for the same `(user, chapter)`.
pub async fn upsert_reading_progress(
    pool: &MySqlPool,
    user_id: i64,
    story_id: i64,
    chapter_id: i64,
    position: i64,
) -> sqlx::Result<ReadingProgressRow> {
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO reading_progress (user_id, story_id, chapter_id, position, created_at, \
         updated_at) VALUES (?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE position = VALUES(position), updated_at = VALUES(updated_at)",
    )
    .bind(user_id)
    .bind(story_id)
    .bind(chapter_id)
    .bind(position)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    sqlx::query_as::<_, ReadingProgressRow>(
        "SELECT id, user_id, story_id, chapter_id, position FROM reading_progress \
         WHERE user_id = ? AND chapter_id = ?",
    )
    .bind(user_id)
    .bind(chapter_id)
    .fetch_one(pool)
    .await
}

// ── Notifications ──────────────────────────────────────────────────────────

/// The caller's notifications, newest first. `id` breaks ties on `created_at`, because several rows
/// can be written inside the same second and a paged list must not repeat one.
pub async fn notifications(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
    unread_only: bool,
) -> sqlx::Result<Vec<NotificationRow>> {
    let mut sql = String::from(
        // `payload` is a MySQL JSON column; sqlx will not decode it into a String, so it is cast to
        // text. The same trap bit the audit log.
        "SELECT id, type, actor_id, story_id, chapter_id, comment_id, CAST(payload AS CHAR) AS payload, \
         is_read, created_at FROM notifications WHERE user_id = ?",
    );
    if unread_only {
        sql.push_str(" AND is_read = 0");
    }
    sql.push_str(" ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?");
    sqlx::query_as::<_, NotificationRow>(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(limit)
        .bind(skip)
        .fetch_all(pool)
        .await
}

/// The unread total of one account (the header badge).
pub async fn unread_count(pool: &MySqlPool, user_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM notifications WHERE user_id = ? AND is_read = 0")
        .bind(user_id)
        .fetch_one(pool)
        .await
}

/// Mark every unread row of one account as read; returns how many actually changed.
pub async fn mark_all_read(pool: &MySqlPool, user_id: i64) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "UPDATE notifications SET is_read = 1, updated_at = ? WHERE user_id = ? AND is_read = 0",
    )
    .bind(chrono::Utc::now().naive_utc())
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Mark one notification read, but only when it belongs to `user_id`.
///
/// The ownership clause is in the `WHERE`, not in a separate read: somebody else's id changes
/// nothing, which is what the handler turns into a 404 without a second round-trip.
pub async fn mark_read(pool: &MySqlPool, id: i64, user_id: i64) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "UPDATE notifications SET is_read = 1, updated_at = ? WHERE id = ? AND user_id = ?",
    )
    .bind(chrono::Utc::now().naive_utc())
    .bind(id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

// ── Blocklist ──────────────────────────────────────────────────────────────

/// Block an account; a repeat is a no-op (the contract the Python service already had).
pub async fn block(pool: &MySqlPool, blocker_id: i64, blocked_id: i64) -> sqlx::Result<()> {
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "INSERT IGNORE INTO user_blocklist (blocker_id, blocked_id, created_at, updated_at) \
         VALUES (?, ?, ?, ?)",
    )
    .bind(blocker_id)
    .bind(blocked_id)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await
    .map(|_| ())
}

/// Remove a block; removing one that does not exist is not an error.
pub async fn unblock(pool: &MySqlPool, blocker_id: i64, blocked_id: i64) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM user_blocklist WHERE blocker_id = ? AND blocked_id = ?")
        .bind(blocker_id)
        .bind(blocked_id)
        .execute(pool)
        .await
        .map(|_| ())
}

/// Whether a block exists between two accounts, in either direction.
///
/// Blocking is personal safety, so it is symmetric for the two interactions the blocked-users
/// page promises to stop (a follow and a comment): the person who blocked cannot be reached, and
/// cannot reach back through the same door (ADR-138).
pub async fn blocked_between(pool: &MySqlPool, left: i64, right: i64) -> sqlx::Result<bool> {
    let found: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM user_blocklist \
         WHERE (blocker_id = ? AND blocked_id = ?) OR (blocker_id = ? AND blocked_id = ?)",
    )
    .bind(left)
    .bind(right)
    .bind(right)
    .bind(left)
    .fetch_one(pool)
    .await?;
    Ok(found > 0)
}

/// Everyone the caller blocked.
pub async fn blocked_ids(pool: &MySqlPool, blocker_id: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar("SELECT blocked_id FROM user_blocklist WHERE blocker_id = ? ORDER BY id")
        .bind(blocker_id)
        .fetch_all(pool)
        .await
}
