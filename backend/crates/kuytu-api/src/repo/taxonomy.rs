//! The `categories` and `tags` tables (public reads only).

use sqlx::{MySql, MySqlPool, QueryBuilder};

use crate::model::taxonomy::{CategoryRow, TagRow};

/// Active categories, ordered by id so `skip`/`limit` is stable — the same fix the Python
/// repository carries.
pub async fn active_categories(
    pool: &MySqlPool,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<CategoryRow>> {
    sqlx::query_as::<_, CategoryRow>(
        "SELECT id, name, slug, description, parent_id, is_active, created_at \
         FROM categories WHERE is_active = 1 ORDER BY id LIMIT ? OFFSET ?",
    )
    .bind(limit)
    .bind(skip)
    .fetch_all(pool)
    .await
}

/// One category by id, active or not (the detail page decides nothing; the list filters).
pub async fn category_by_id(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<CategoryRow>> {
    sqlx::query_as::<_, CategoryRow>(
        "SELECT id, name, slug, description, parent_id, is_active, created_at \
         FROM categories WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Active tags, ordered by id.
pub async fn active_tags(pool: &MySqlPool, skip: u64, limit: u64) -> sqlx::Result<Vec<TagRow>> {
    sqlx::query_as::<_, TagRow>(
        "SELECT id, name, slug, is_active, created_at FROM tags \
         WHERE is_active = 1 ORDER BY id LIMIT ? OFFSET ?",
    )
    .bind(limit)
    .bind(skip)
    .fetch_all(pool)
    .await
}

/// One tag by id.
pub async fn tag_by_id(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<TagRow>> {
    sqlx::query_as::<_, TagRow>(
        "SELECT id, name, slug, is_active, created_at FROM tags WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// An admin category row: the public shape plus how many *published* stories carry it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CategoryAdminRow {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub parent_id: Option<i64>,
    pub is_active: bool,
    pub created_at: chrono::NaiveDateTime,
    pub usage_count: i64,
}

/// An admin tag row, same idea.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TagAdminRow {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub is_active: bool,
    pub created_at: chrono::NaiveDateTime,
    pub usage_count: i64,
}

/// The orderings the admin taxonomy lists accept (a whitelist, never interpolation).
///
/// Each clause ends on `t.id` in the same direction as its column, so a page of tied rows
/// (`is_active`, `parent_id`, a second-precision `created_at`, two categories with the same slug
/// prefix) is still a total order (ADR-134, ADR-140).
fn admin_order(column: &str, descending: bool, allowed: &[&str]) -> Option<&'static str> {
    if !allowed.contains(&column) {
        return None;
    }
    let direction = if descending { "DESC" } else { "ASC" };
    Some(match (column, direction) {
        ("id", "DESC") => "ORDER BY t.id DESC",
        ("id", "ASC") => "ORDER BY t.id ASC",
        ("name", "DESC") => "ORDER BY t.name DESC, t.id DESC",
        ("name", "ASC") => "ORDER BY t.name ASC, t.id ASC",
        ("slug", "DESC") => "ORDER BY t.slug DESC, t.id DESC",
        ("slug", "ASC") => "ORDER BY t.slug ASC, t.id ASC",
        ("parent_id", "DESC") => "ORDER BY t.parent_id DESC, t.id DESC",
        ("parent_id", "ASC") => "ORDER BY t.parent_id ASC, t.id ASC",
        ("is_active", "DESC") => "ORDER BY t.is_active DESC, t.id DESC",
        ("is_active", "ASC") => "ORDER BY t.is_active ASC, t.id ASC",
        ("created_at", "DESC") => "ORDER BY t.created_at DESC, t.id DESC",
        _ => "ORDER BY t.created_at ASC, t.id ASC",
    })
}

/// The columns `/admin/categories` may sort on.
pub const CATEGORY_SORTS: &[&str] = &["id", "name", "slug", "parent_id", "is_active", "created_at"];
/// The columns `/admin/tags` may sort on.
pub const TAG_SORTS: &[&str] = &["id", "name", "slug", "is_active", "created_at"];

/// The order clause for `/admin/categories`, or `None` when the column is not allowed.
pub fn category_order(column: &str, descending: bool) -> Option<&'static str> {
    admin_order(column, descending, CATEGORY_SORTS)
}

/// The order clause for `/admin/tags`.
pub fn tag_order(column: &str, descending: bool) -> Option<&'static str> {
    admin_order(column, descending, TAG_SORTS)
}

/// Every category with its published-story count, inactive rows included.
pub async fn admin_categories(
    pool: &MySqlPool,
    skip: u64,
    limit: u64,
    order: &'static str,
) -> sqlx::Result<Vec<CategoryAdminRow>> {
    let sql = format!(
        "SELECT t.id, t.name, t.slug, t.description, t.parent_id, t.is_active, t.created_at, \
         (SELECT COUNT(DISTINCT sc.story_id) FROM story_categories sc \
          JOIN stories s ON s.id = sc.story_id \
          WHERE sc.category_id = t.id AND s.status = 'published' AND s.deleted_at IS NULL \
         ) AS usage_count FROM categories t {order} LIMIT ? OFFSET ?"
    );
    sqlx::query_as::<_, CategoryAdminRow>(sqlx::AssertSqlSafe(sql))
        .bind(limit)
        .bind(skip)
        .fetch_all(pool)
        .await
}

/// Every tag with its published-story count.
pub async fn admin_tags(
    pool: &MySqlPool,
    skip: u64,
    limit: u64,
    order: &'static str,
) -> sqlx::Result<Vec<TagAdminRow>> {
    let sql = format!(
        "SELECT t.id, t.name, t.slug, t.is_active, t.created_at, \
         (SELECT COUNT(DISTINCT st.story_id) FROM story_tags st \
          JOIN stories s ON s.id = st.story_id \
          WHERE st.tag_id = t.id AND s.status = 'published' AND s.deleted_at IS NULL \
         ) AS usage_count FROM tags t {order} LIMIT ? OFFSET ?"
    );
    sqlx::query_as::<_, TagAdminRow>(sqlx::AssertSqlSafe(sql))
        .bind(limit)
        .bind(skip)
        .fetch_all(pool)
        .await
}

/// How many categories exist (the admin list's `X-Total-Count`).
pub async fn count_categories(pool: &MySqlPool) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM categories")
        .fetch_one(pool)
        .await
}

/// How many tags exist.
pub async fn count_tags(pool: &MySqlPool) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM tags")
        .fetch_one(pool)
        .await
}

/// A category by slug, for the duplicate check on create/update.
pub async fn category_by_slug(pool: &MySqlPool, slug: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT id FROM categories WHERE slug = ?")
        .bind(slug)
        .fetch_optional(pool)
        .await
}

/// A tag by slug.
pub async fn tag_by_slug(pool: &MySqlPool, slug: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT id FROM tags WHERE slug = ?")
        .bind(slug)
        .fetch_optional(pool)
        .await
}

/// Insert a category and return it.
pub async fn create_category(
    pool: &MySqlPool,
    name: &str,
    slug: &str,
    description: Option<&str>,
    parent_id: Option<i64>,
) -> sqlx::Result<CategoryRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO categories (name, slug, description, parent_id, is_active, created_at, \
         updated_at) VALUES (?, ?, ?, ?, 1, ?, ?)",
    )
    .bind(name)
    .bind(slug)
    .bind(description)
    .bind(parent_id)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    category_by_id(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// Insert a tag and return it.
pub async fn create_tag(pool: &MySqlPool, name: &str, slug: &str) -> sqlx::Result<TagRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO tags (name, slug, is_active, created_at, updated_at) VALUES (?, ?, 1, ?, ?)",
    )
    .bind(name)
    .bind(slug)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    tag_by_id(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// The mutable columns of a category (`None` leaves a column alone).
#[derive(Debug, Default)]
pub struct CategoryChanges {
    pub name: Option<String>,
    pub slug: Option<String>,
    pub description: Option<Option<String>>,
    pub parent_id: Option<Option<i64>>,
    pub is_active: Option<bool>,
}

/// The mutable columns of a tag.
#[derive(Debug, Default)]
pub struct TagChanges {
    pub name: Option<String>,
    pub slug: Option<String>,
    pub is_active: Option<bool>,
}

/// Apply a category change set; `None` when the row is gone.
pub async fn update_category(
    pool: &MySqlPool,
    id: i64,
    changes: &CategoryChanges,
) -> sqlx::Result<Option<CategoryRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("UPDATE categories SET ");
    let mut separated = builder.separated(", ");
    macro_rules! set {
        ($field:expr, $column:literal) => {
            if let Some(value) = $field.as_ref() {
                separated.push(concat!($column, " = "));
                separated.push_bind_unseparated(value.clone());
            }
        };
    }
    set!(changes.name, "name");
    set!(changes.slug, "slug");
    set!(changes.description, "description");
    set!(changes.parent_id, "parent_id");
    set!(changes.is_active, "is_active");
    separated.push_unseparated(", updated_at = ");
    separated.push_bind_unseparated(chrono::Utc::now().naive_utc());
    builder.push(" WHERE id = ");
    builder.push_bind(id);
    builder.build().execute(pool).await?;
    category_by_id(pool, id).await
}

/// Apply a tag change set.
pub async fn update_tag(
    pool: &MySqlPool,
    id: i64,
    changes: &TagChanges,
) -> sqlx::Result<Option<TagRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("UPDATE tags SET ");
    let mut separated = builder.separated(", ");
    macro_rules! set {
        ($field:expr, $column:literal) => {
            if let Some(value) = $field.as_ref() {
                separated.push(concat!($column, " = "));
                separated.push_bind_unseparated(value.clone());
            }
        };
    }
    set!(changes.name, "name");
    set!(changes.slug, "slug");
    set!(changes.is_active, "is_active");
    separated.push_unseparated(", updated_at = ");
    separated.push_bind_unseparated(chrono::Utc::now().naive_utc());
    builder.push(" WHERE id = ");
    builder.push_bind(id);
    builder.build().execute(pool).await?;
    tag_by_id(pool, id).await
}

/// How many published stories carry a category (the `409 CATEGORY_IN_USE` guard).
pub async fn published_usage_category(pool: &MySqlPool, id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(DISTINCT sc.story_id) FROM story_categories sc \
         JOIN stories s ON s.id = sc.story_id \
         WHERE sc.category_id = ? AND s.status = 'published' AND s.deleted_at IS NULL",
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

/// The tag counterpart of [`published_usage_category`].
pub async fn published_usage_tag(pool: &MySqlPool, id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(DISTINCT st.story_id) FROM story_tags st \
         JOIN stories s ON s.id = st.story_id \
         WHERE st.tag_id = ? AND s.status = 'published' AND s.deleted_at IS NULL",
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

/// What one detach changed; the wire shape the admin panel shows.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct DetachOutcome {
    pub detached_stories: i64,
    pub published_stories: i64,
    pub inactive_stories: i64,
}

/// Remove a category from every live story it is attached to (ADR-040).
///
/// Detaches drafts and pending stories too: publishing does not re-validate the taxonomy, so a
/// leftover assignment on a draft would become a dead `/category/<slug>` link on approval.
pub async fn detach_category(pool: &MySqlPool, category_id: i64) -> sqlx::Result<DetachOutcome> {
    detach(pool, "story_categories", "category_id", category_id).await
}

/// Remove a tag from every live story it is attached to.
pub async fn detach_tag(pool: &MySqlPool, tag_id: i64) -> sqlx::Result<DetachOutcome> {
    detach(pool, "story_tags", "tag_id", tag_id).await
}

/// The shared detach: count the outcomes, then delete the junction rows in one statement.
async fn detach(
    pool: &MySqlPool,
    table: &str,
    column: &str,
    record_id: i64,
) -> sqlx::Result<DetachOutcome> {
    if table != "story_categories" && table != "story_tags" {
        return Err(sqlx::Error::Protocol("unknown junction table".to_owned()));
    }
    if column != "category_id" && column != "tag_id" {
        return Err(sqlx::Error::Protocol("unknown junction column".to_owned()));
    }
    let count_sql = format!(
        "SELECT COUNT(*) FROM {table} j JOIN stories s ON s.id = j.story_id \
         WHERE j.{column} = ? AND j.story_id IN (SELECT id FROM stories WHERE deleted_at IS NULL)"
    );
    let published_sql = format!(
        "SELECT COUNT(*) FROM {table} j JOIN stories s ON s.id = j.story_id \
         WHERE j.{column} = ? AND s.status = 'published' AND s.deleted_at IS NULL"
    );
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(count_sql))
        .bind(record_id)
        .fetch_one(pool)
        .await?;
    let published: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(published_sql))
        .bind(record_id)
        .fetch_one(pool)
        .await?;
    if total > 0 {
        let delete_sql = format!(
            "DELETE FROM {table} WHERE {column} = ? AND story_id IN \
             (SELECT id FROM stories WHERE deleted_at IS NULL)"
        );
        sqlx::query(sqlx::AssertSqlSafe(delete_sql))
            .bind(record_id)
            .execute(pool)
            .await?;
    }
    Ok(DetachOutcome {
        detached_stories: total,
        published_stories: published,
        inactive_stories: total - published,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both admin taxonomy lists page by `LIMIT/OFFSET`: a boolean, a parent id, two names or a
    /// second-precision timestamp can tie, so every accepted ordering ends on `t.id` in the same
    /// direction (ADR-134, ADR-140). The unknown-column refusal is part of the whitelist contract.
    #[test]
    fn every_ordering_breaks_ties_by_id() {
        for columns in [CATEGORY_SORTS, TAG_SORTS] {
            for column in columns {
                for descending in [true, false] {
                    let clause = admin_order(column, descending, columns).expect(column);
                    if *column == "id" {
                        let expected = if descending {
                            "ORDER BY t.id DESC"
                        } else {
                            "ORDER BY t.id ASC"
                        };
                        assert_eq!(clause, expected);
                        continue;
                    }
                    let suffix = if descending {
                        ", t.id DESC"
                    } else {
                        ", t.id ASC"
                    };
                    assert!(
                        clause.ends_with(suffix),
                        "{column} ({descending}) cannot order tied rows: {clause}"
                    );
                }
            }
        }
        assert!(category_order("drop table", true).is_none());
        assert!(tag_order("not_a_column", false).is_none());
    }
}
