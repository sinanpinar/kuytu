//! The `stories` table and its junctions.
//!
//! The public listing is the most filter-heavy query in the application, so it is built with
//! `QueryBuilder`: SQL fragments are literal and every value is bound, which is the sanctioned way
//! to assemble a variable number of predicates in sqlx 0.9 without weakening the injection guard.

use std::collections::HashMap;

use chrono::NaiveDateTime;
use sqlx::{MySql, MySqlPool, QueryBuilder};

use crate::model::story::{StoryCategoryRow, StoryRow, StoryTagRow};

/// The words the AND rule works on: duplicates dropped, single characters ignored, at most five.
///
/// `"magic  dragons magic"` becomes `["magic", "dragons"]`. The limit is the Python one and
/// protects the FULLTEXT query from a pasted paragraph.
pub fn search_tokens(query: Option<&str>, limit: usize) -> Vec<String> {
    let Some(query) = query else {
        return Vec::new();
    };
    let mut tokens: Vec<String> = Vec::new();
    for raw in query.split_whitespace() {
        let token = raw.trim();
        if token.chars().count() < 2 || tokens.iter().any(|seen| seen == token) {
            continue;
        }
        tokens.push(token.to_owned());
        if tokens.len() >= limit {
            break;
        }
    }
    tokens
}

/// Escape the LIKE metacharacters so a literal `%` in a search box is a literal `%`.
fn like_pattern(token: &str) -> String {
    let escaped = token
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

/// The filters a listing can carry.
#[derive(Debug, Default, Clone)]
pub struct StoryFilters {
    pub query: Option<String>,
    pub category_ids: Vec<i64>,
    pub tag_slugs: Vec<String>,
    pub sort: String,
}

/// The order clause for one `sort` value. A whitelist: anything unrecognised is `newest`, never
/// interpolated.
///
/// `popular` stays `word_count DESC` — the catalogue calls it "Longest first" and existing links
/// keep their meaning. `most_read` and `most_liked` are the readership orders (ADR-136): a stored
/// counter for reads, a derived join for likes, both ending on `id` so a page of tied rows is
/// still a total order (ADR-134). Shared by the catalogue and an author's shelf (ADR-137).
pub fn order_clause(sort: &str) -> &'static str {
    match sort {
        "oldest" => "ORDER BY s.published_at ASC, s.id ASC",
        "popular" => "ORDER BY s.word_count DESC, s.published_at DESC, s.id DESC",
        "most_read" => "ORDER BY s.view_count DESC, s.published_at DESC, s.id DESC",
        "most_liked" => "ORDER BY lc.like_count DESC, s.published_at DESC, s.id DESC",
        _ => "ORDER BY s.published_at DESC, s.id DESC",
    }
}

/// The extra join an order needs, or an empty string for orders that need none.
///
/// Likes live in `story_likes`; the derived table counts them once per story so the ORDER BY reads
/// a plain column instead of running a correlated subquery per row.
pub fn order_join(sort: &str) -> &'static str {
    match sort {
        "most_liked" => {
            " LEFT JOIN (SELECT story_id, COUNT(*) AS like_count FROM story_likes \
              GROUP BY story_id) lc ON lc.story_id = s.id"
        }
        _ => "",
    }
}

impl StoryFilters {
    /// The order clause of this filter set.
    fn order(&self) -> &'static str {
        order_clause(&self.sort)
    }

    /// The extra join this order needs.
    fn order_join(&self) -> &'static str {
        order_join(&self.sort)
    }
}

/// Push the shared `WHERE` predicates (published, not deleted, filters) onto `builder`.
///
/// **Search tokens are not part of the `WHERE` clause** (ADR-099). Each token becomes a *source*
/// joined on `story_id` by [`push_token_sources`]; inside that source the fulltext `MATCH` is the
/// driving predicate and the two taxonomy lookups are separate `UNION` branches. The old shape —
/// `WHERE (MATCH(...) OR EXISTS(...) OR EXISTS(...))` — gave MySQL no usable index: measured on
/// 50 000 stories it scanned every published row (45 000) and ran two correlated subqueries per row,
/// **618 ms**. As a joined source the plan is `Full-text index search` (6 250 rows, 44 ms) plus one
/// primary-key lookup per candidate: **71 ms**.
fn push_filters(builder: &mut QueryBuilder<MySql>, filters: &StoryFilters) {
    builder.push(" WHERE s.status = 'published' AND s.deleted_at IS NULL");

    // One `EXISTS` per requested id: several ids mean "carries all of them" (AND), which is what a
    // landing page with two selected categories means.
    for id in &filters.category_ids {
        builder.push(
            " AND EXISTS (SELECT 1 FROM story_categories sc \
             WHERE sc.story_id = s.id AND sc.category_id = ",
        );
        builder.push_bind(*id);
        builder.push(")");
    }
    for slug in &filters.tag_slugs {
        builder.push(
            " AND EXISTS (SELECT 1 FROM story_tags st JOIN tags t ON t.id = st.tag_id \
             WHERE st.story_id = s.id AND t.slug = ",
        );
        builder.push_bind(slug.clone());
        builder.push(")");
    }
}

/// Push one derived table per search token, and join them (and `stories s`) to the builder.
///
/// Each token means "the story carries this word in its title/description **or** in a category name
/// **or** in a tag" — the `UNION` (which deduplicates) is that OR, and MySQL can materialise each
/// branch with its own index instead of abandoning the fulltext one. Tokens are still AND-ed, which
/// is the join on `story_id`. `STRAIGHT_JOIN` makes the derived table the driver: without it the
/// optimizer starts from `stories` and reads the union per row (226 ms measured), which is the
/// defect this replaces.
fn push_token_sources(builder: &mut QueryBuilder<MySql>, tokens: &[String]) {
    if tokens.is_empty() {
        builder.push(" FROM stories s");
        return;
    }

    builder.push(" FROM (");
    push_token_source(builder, &tokens[0]);
    builder.push(") m0");
    for (index, token) in tokens.iter().enumerate().skip(1) {
        builder.push(" STRAIGHT_JOIN (");
        push_token_source(builder, token);
        builder.push(format!(") m{index} ON m{index}.story_id = m0.story_id"));
    }
    builder.push(" STRAIGHT_JOIN stories s ON s.id = m0.story_id");
}

/// The id set of one token: fulltext title/description, category name/slug, tag name/slug.
fn push_token_source(builder: &mut QueryBuilder<MySql>, token: &str) {
    let pattern = like_pattern(token);
    let boolean = format!("+{token}*");
    // The fulltext half uses BOOLEAN mode with a prefix wildcard (what a reader types is a word
    // beginning); the taxonomy half uses LIKE, because a category name is a short string and
    // `wife` should find `wife-sharing`.
    builder.push("SELECT id AS story_id FROM stories WHERE MATCH (title, description) AGAINST (");
    builder.push_bind(boolean);
    builder.push(" IN BOOLEAN MODE)");
    builder.push(
        " UNION SELECT sc.story_id FROM story_categories sc JOIN categories c \
         ON c.id = sc.category_id WHERE c.name LIKE ",
    );
    builder.push_bind(pattern.clone());
    builder.push(" ESCAPE '\\\\' OR c.slug LIKE ");
    builder.push_bind(pattern.clone());
    builder.push(" ESCAPE '\\\\'");
    builder.push(
        " UNION SELECT st.story_id FROM story_tags st JOIN tags t ON t.id = st.tag_id \
         WHERE t.name LIKE ",
    );
    builder.push_bind(pattern.clone());
    builder.push(" ESCAPE '\\\\' OR t.slug LIKE ");
    builder.push_bind(pattern);
    builder.push(" ESCAPE '\\\\'");
}

/// One page of published stories (the public listing and `/search/stories`).
pub async fn list_published(
    pool: &MySqlPool,
    filters: &StoryFilters,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<StoryRow>> {
    let tokens = search_tokens(filters.query.as_deref(), 5);
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("SELECT ");
    builder.push(StoryRow::COLUMNS);
    push_token_sources(&mut builder, &tokens);
    builder.push(StoryRow::CASE_JOIN);
    builder.push(filters.order_join());
    push_filters(&mut builder, filters);
    builder.push(" ");
    builder.push(filters.order());
    builder.push(" LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<StoryRow>().fetch_all(pool).await
}

/// How many stories the same filters match (the `X-Total-Count` header).
pub async fn count_published(pool: &MySqlPool, filters: &StoryFilters) -> sqlx::Result<i64> {
    let tokens = search_tokens(filters.query.as_deref(), 5);
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("SELECT COUNT(*)");
    push_token_sources(&mut builder, &tokens);
    push_filters(&mut builder, filters);
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// One story by id, soft-deleted rows excluded.
pub async fn get_by_id(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<StoryRow>> {
    let sql = format!(
        "SELECT {} FROM stories s{} WHERE s.id = ? AND s.deleted_at IS NULL",
        StoryRow::COLUMNS,
        StoryRow::CASE_JOIN
    );
    sqlx::query_as::<_, StoryRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// The stories of one author.
///
/// `published_only` is the public author shelf; the studio list keeps drafts and rejected stories
/// and always sorts by the latest edit. The shelf honours `sort` through the same whitelist the
/// catalogue uses (ADR-137) — an author with thirty stories deserves "most read" as much as the
/// catalogue does.
pub async fn by_author(
    pool: &MySqlPool,
    author_id: i64,
    published_only: bool,
    sort: &str,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<StoryRow>> {
    let mut sql = format!(
        "SELECT {} FROM stories s{}",
        StoryRow::COLUMNS,
        StoryRow::CASE_JOIN
    );
    if published_only {
        sql.push_str(order_join(sort));
    }
    sql.push_str(" WHERE s.author_id = ? AND s.deleted_at IS NULL");
    if published_only {
        sql.push_str(" AND s.status = 'published'");
        sql.push(' ');
        sql.push_str(order_clause(sort));
    } else {
        sql.push_str(" ORDER BY s.created_at DESC, s.id DESC");
    }
    sql.push_str(" LIMIT ? OFFSET ?");
    sqlx::query_as::<_, StoryRow>(sqlx::AssertSqlSafe(sql))
        .bind(author_id)
        .bind(limit)
        .bind(skip)
        .fetch_all(pool)
        .await
}

/// How many published stories one author has (the `X-Total-Count` of the public shelf).
pub async fn count_by_author(pool: &MySqlPool, author_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM stories s \
         WHERE s.author_id = ? AND s.deleted_at IS NULL AND s.status = 'published'",
    )
    .bind(author_id)
    .fetch_one(pool)
    .await
}

/// The categories of many stories in one query (`{story_id: [category]}`), so a list page never
/// runs one query per row.
pub async fn categories_for_stories(
    pool: &MySqlPool,
    story_ids: &[i64],
) -> sqlx::Result<HashMap<i64, Vec<StoryCategoryRow>>> {
    if story_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "SELECT sc.story_id, c.id, c.name, c.slug FROM story_categories sc \
         JOIN categories c ON c.id = sc.category_id WHERE sc.story_id IN (",
    );
    let mut separated = builder.separated(", ");
    for id in story_ids {
        separated.push_bind(*id);
    }
    separated.push_unseparated(") ORDER BY c.name");
    let rows = builder
        .build_query_as::<StoryCategoryRow>()
        .fetch_all(pool)
        .await?;
    Ok(group_by_story(rows, |row| row.story_id))
}

/// The tags of many stories in one query.
pub async fn tags_for_stories(
    pool: &MySqlPool,
    story_ids: &[i64],
) -> sqlx::Result<HashMap<i64, Vec<StoryTagRow>>> {
    if story_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "SELECT st.story_id, t.id, t.name, t.slug FROM story_tags st \
         JOIN tags t ON t.id = st.tag_id WHERE st.story_id IN (",
    );
    let mut separated = builder.separated(", ");
    for id in story_ids {
        separated.push_bind(*id);
    }
    separated.push_unseparated(") ORDER BY t.name");
    let rows = builder
        .build_query_as::<StoryTagRow>()
        .fetch_all(pool)
        .await?;
    Ok(group_by_story(rows, |row| row.story_id))
}

/// One row of a grouped relation count.
#[derive(Debug, sqlx::FromRow)]
struct IdCountRow {
    story_id: i64,
    total: i64,
}

/// Count the rows of one story-scoped relation table for a set of story ids, in one query.
///
/// `table` is an internal literal (`story_likes` / `story_favorites`), never caller input.
async fn relation_counts(
    pool: &MySqlPool,
    table: &str,
    story_ids: &[i64],
) -> sqlx::Result<HashMap<i64, i64>> {
    if story_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(format!(
        "SELECT story_id, COUNT(*) AS total FROM {table} WHERE story_id IN ("
    ));
    let mut separated = builder.separated(", ");
    for id in story_ids {
        separated.push_bind(*id);
    }
    separated.push_unseparated(") GROUP BY story_id");
    let rows = builder
        .build_query_as::<IdCountRow>()
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.story_id, row.total))
        .collect())
}

/// Like and favourite totals for a page of stories, two grouped queries for the whole page.
///
/// The counters are derived, not stored: account deletion and the e2e purge delete the relation
/// rows directly, so a denormalised column would drift with no writer to blame (ADR-136).
pub async fn social_counts(
    pool: &MySqlPool,
    story_ids: &[i64],
) -> sqlx::Result<HashMap<i64, (i64, i64)>> {
    let likes = relation_counts(pool, "story_likes", story_ids).await?;
    let favorites = relation_counts(pool, "story_favorites", story_ids).await?;
    let mut counts: HashMap<i64, (i64, i64)> = HashMap::new();
    for id in story_ids {
        let like_count = likes.get(id).copied().unwrap_or(0);
        let favorite_count = favorites.get(id).copied().unwrap_or(0);
        counts.insert(*id, (like_count, favorite_count));
    }
    Ok(counts)
}

/// Group junction rows by their story id.
fn group_by_story<T>(rows: Vec<T>, story_id: impl Fn(&T) -> i64) -> HashMap<i64, Vec<T>> {
    let mut grouped: HashMap<i64, Vec<T>> = HashMap::new();
    for row in rows {
        let key = story_id(&row);
        grouped.entry(key).or_default().push(row);
    }
    grouped
}

/// Insert a draft story, give it a case row and return it.
#[allow(clippy::too_many_arguments)]
pub async fn create_draft(
    pool: &MySqlPool,
    author_id: i64,
    title: &str,
    description: Option<&str>,
    cover_url: Option<&str>,
    is_ai_generated: bool,
) -> sqlx::Result<StoryRow> {
    let now = chrono::Utc::now().naive_utc();
    let mut tx = pool.begin().await?;
    let result = sqlx::query(
        "INSERT INTO stories (author_id, title, description, cover_url, status, word_count, \
         is_ai_generated, submission_revision, created_at, updated_at) \
         VALUES (?, ?, ?, ?, 'draft', 0, ?, 1, ?, ?)",
    )
    .bind(author_id)
    .bind(title)
    .bind(description)
    .bind(cover_url)
    .bind(is_ai_generated)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    let id = result.last_insert_id() as i64;
    crate::repo::case::ensure(&mut tx, "story", id).await?;
    tx.commit().await?;
    get_by_id(pool, id).await?.ok_or(sqlx::Error::RowNotFound)
}

/// The story columns an edit may touch. `None` leaves a column alone.
#[derive(Debug, Default)]
pub struct StoryChanges {
    pub title: Option<String>,
    pub description: Option<Option<String>>,
    pub cover_url: Option<Option<String>>,
    pub is_ai_generated: Option<bool>,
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

impl StoryChanges {
    /// True when nothing would be written.
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.description.is_none()
            && self.cover_url.is_none()
            && self.is_ai_generated.is_none()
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

/// Apply a change set; `None` when the story does not exist (or is deleted).
pub async fn update(
    pool: &MySqlPool,
    story_id: i64,
    changes: &StoryChanges,
) -> sqlx::Result<Option<StoryRow>> {
    if changes.is_empty() {
        return get_by_id(pool, story_id).await;
    }
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("UPDATE stories SET ");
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
    set!(changes.description, "description");
    set!(changes.cover_url, "cover_url");
    set!(changes.is_ai_generated, "is_ai_generated");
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
    builder.push_bind(story_id);
    builder.build().execute(pool).await?;
    get_by_id(pool, story_id).await
}

/// Replace a story's categories.
pub async fn set_categories(
    pool: &MySqlPool,
    story_id: i64,
    category_ids: &[i64],
) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM story_categories WHERE story_id = ?")
        .bind(story_id)
        .execute(&mut *tx)
        .await?;
    let now = chrono::Utc::now().naive_utc();
    for id in category_ids {
        sqlx::query(
            "INSERT INTO story_categories (story_id, category_id, created_at, updated_at) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(story_id)
        .bind(id)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Replace a story's tags.
pub async fn set_tags(pool: &MySqlPool, story_id: i64, tag_ids: &[i64]) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM story_tags WHERE story_id = ?")
        .bind(story_id)
        .execute(&mut *tx)
        .await?;
    let now = chrono::Utc::now().naive_utc();
    for id in tag_ids {
        sqlx::query(
            "INSERT INTO story_tags (story_id, tag_id, created_at, updated_at) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(story_id)
        .bind(id)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// How many of `ids` are active categories (the write-side validation).
pub async fn count_active_categories(pool: &MySqlPool, ids: &[i64]) -> sqlx::Result<i64> {
    count_active(pool, "categories", ids).await
}

/// How many of `ids` are active tags.
pub async fn count_active_tags(pool: &MySqlPool, ids: &[i64]) -> sqlx::Result<i64> {
    count_active(pool, "tags", ids).await
}

async fn count_active(pool: &MySqlPool, table: &str, ids: &[i64]) -> sqlx::Result<i64> {
    if ids.is_empty() {
        return Ok(0);
    }
    // `table` is one of two literals chosen by the caller, never user input.
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(format!(
        "SELECT COUNT(*) FROM {table} WHERE is_active = 1 AND id IN ("
    ));
    let mut separated = builder.separated(", ");
    for id in ids {
        separated.push_bind(*id);
    }
    separated.push_unseparated(")");
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// The `(id, slug)` of every retired category or tag still attached to a story.
///
/// Publishing is the moment the record becomes a public link, so an approval prunes these first
/// (the `/category/<slug>` page only resolves active rows).
pub async fn inactive_records(
    pool: &MySqlPool,
    story_id: i64,
) -> sqlx::Result<(Vec<(i64, String)>, Vec<(i64, String)>)> {
    let categories: Vec<(i64, String)> = sqlx::query_as(
        "SELECT c.id, c.slug FROM story_categories sc JOIN categories c \
         ON c.id = sc.category_id WHERE sc.story_id = ? AND c.is_active = 0",
    )
    .bind(story_id)
    .fetch_all(pool)
    .await?;
    let tags: Vec<(i64, String)> = sqlx::query_as(
        "SELECT t.id, t.slug FROM story_tags st JOIN tags t ON t.id = st.tag_id \
         WHERE st.story_id = ? AND t.is_active = 0",
    )
    .bind(story_id)
    .fetch_all(pool)
    .await?;
    Ok((categories, tags))
}

/// Remove specific records from a story's junctions (the approval-time prune).
pub async fn prune_records(
    pool: &MySqlPool,
    story_id: i64,
    category_ids: &[i64],
    tag_ids: &[i64],
) -> sqlx::Result<()> {
    for id in category_ids {
        sqlx::query("DELETE FROM story_categories WHERE story_id = ? AND category_id = ?")
            .bind(story_id)
            .bind(id)
            .execute(pool)
            .await?;
    }
    for id in tag_ids {
        sqlx::query("DELETE FROM story_tags WHERE story_id = ? AND tag_id = ?")
            .bind(story_id)
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// `(id, is_active)` for every requested category id that exists.
///
/// The writer needs to tell "unknown" from "retired" because the Python service refuses them with
/// different sentences, and a refused assignment is a 422 the form shows against the field.
pub async fn existing_categories(pool: &MySqlPool, ids: &[i64]) -> sqlx::Result<Vec<(i64, bool)>> {
    existing_named(pool, "categories", ids).await
}

/// `(id, is_active)` for every requested tag id that exists.
pub async fn existing_tags(pool: &MySqlPool, ids: &[i64]) -> sqlx::Result<Vec<(i64, bool)>> {
    existing_named(pool, "tags", ids).await
}

async fn existing_named(
    pool: &MySqlPool,
    table: &str,
    ids: &[i64],
) -> sqlx::Result<Vec<(i64, bool)>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    // `table` is one of two literals chosen by the caller, never user input.
    let mut builder: QueryBuilder<MySql> =
        QueryBuilder::new(format!("SELECT id, is_active FROM {table} WHERE id IN ("));
    let mut separated = builder.separated(", ");
    for id in ids {
        separated.push_bind(*id);
    }
    separated.push_unseparated(")");
    builder
        .build_query_as::<(i64, bool)>()
        .fetch_all(pool)
        .await
}

/// `(total, published, rejected)` stories of one author — the case page's history counters.
pub async fn author_story_counts(
    pool: &MySqlPool,
    author_id: i64,
) -> sqlx::Result<(i64, i64, i64)> {
    sqlx::query_as(
        "SELECT COUNT(*), \
         CAST(COALESCE(SUM(status = 'published'), 0) AS SIGNED), \
         CAST(COALESCE(SUM(status = 'rejected'), 0) AS SIGNED) \
         FROM stories WHERE author_id = ? AND deleted_at IS NULL",
    )
    .bind(author_id)
    .fetch_one(pool)
    .await
}

/// Every story id of one author (the deletion path invalidates their cache entries).
pub async fn ids_by_author(pool: &MySqlPool, author_id: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar("SELECT id FROM stories WHERE author_id = ?")
        .bind(author_id)
        .fetch_all(pool)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_drop_duplicates_and_single_characters() {
        assert_eq!(
            search_tokens(Some("magic  dragons magic"), 5),
            vec!["magic", "dragons"]
        );
    }

    #[test]
    fn tokens_stop_at_the_limit() {
        let found = search_tokens(Some("one two three four five six seven"), 5);
        assert_eq!(found.len(), 5);
        assert_eq!(found[4], "five");
    }

    #[test]
    fn an_absent_or_short_query_has_no_tokens() {
        assert!(search_tokens(None, 5).is_empty());
        assert!(search_tokens(Some("a b c"), 5).is_empty());
        assert!(search_tokens(Some("   "), 5).is_empty());
    }

    #[test]
    fn like_metacharacters_are_escaped() {
        // A reader who types `100%` must not match everything.
        assert_eq!(like_pattern("100%"), "%100\\%%");
        assert_eq!(like_pattern("a_b"), "%a\\_b%");
        assert_eq!(like_pattern("plain"), "%plain%");
    }

    #[test]
    fn the_sort_whitelist_falls_back_to_newest() {
        let filters = StoryFilters {
            sort: "inject me".to_owned(),
            ..Default::default()
        };
        assert_eq!(filters.order(), "ORDER BY s.published_at DESC, s.id DESC");
        let filters = StoryFilters {
            sort: "oldest".to_owned(),
            ..Default::default()
        };
        assert_eq!(filters.order(), "ORDER BY s.published_at ASC, s.id ASC");
    }

    /// The readership orders (ADR-136): `most_read` sorts on the stored counter, `most_liked` on
    /// the derived like count and brings its join along; no other order may carry that join.
    #[test]
    fn the_readership_orders_sort_on_counters_and_tie_break_on_id() {
        let most_read = StoryFilters {
            sort: "most_read".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            most_read.order(),
            "ORDER BY s.view_count DESC, s.published_at DESC, s.id DESC"
        );
        assert_eq!(most_read.order_join(), "");

        let most_liked = StoryFilters {
            sort: "most_liked".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            most_liked.order(),
            "ORDER BY lc.like_count DESC, s.published_at DESC, s.id DESC"
        );
        assert!(
            most_liked
                .order_join()
                .contains("LEFT JOIN (SELECT story_id, COUNT(*) AS like_count")
        );
        assert!(most_liked.order_join().contains("FROM story_likes"));

        let newest = StoryFilters::default();
        assert_eq!(newest.order_join(), "");
    }

    /// Every catalogue ordering is a total order. The dates, the word count and the counters it
    /// sorts on can tie, and the catalogue pages by `LIMIT/OFFSET` — `"popular"` was the last one
    /// without an `s.id` tiebreaker (ADR-140; the others got theirs in ADR-134/136).
    #[test]
    fn every_story_ordering_ends_on_id() {
        for (sort, suffix) in [
            ("newest", ", s.id DESC"),
            ("unknown", ", s.id DESC"),
            ("oldest", ", s.id ASC"),
            ("popular", ", s.id DESC"),
            ("most_read", ", s.id DESC"),
            ("most_liked", ", s.id DESC"),
        ] {
            let clause = order_clause(sort);
            assert!(
                clause.ends_with(suffix),
                "{sort} cannot order tied rows: {clause}"
            );
        }
        assert_eq!(
            order_clause("popular"),
            "ORDER BY s.word_count DESC, s.published_at DESC, s.id DESC"
        );
    }

    /// A search token must reach the fulltext index as a *source*, not as an `OR` inside `WHERE`.
    ///
    /// This is a string guard, not a plan assertion: the plan itself was measured on 50 000 stories
    /// (`EXPLAIN ANALYZE`, `test-results/faz1/b92-explain.txt`) — 618 ms with the old `OR EXISTS`
    /// shape against 71 ms with the union joined as the driver. A future edit that folds the token
    /// back into `WHERE` would keep the results identical and silently lose the index, which is
    /// exactly what this asserts against.
    #[test]
    fn a_search_token_is_a_joined_source_not_a_where_clause() {
        let filters = StoryFilters {
            query: Some("magic dragons".to_owned()),
            ..Default::default()
        };
        let tokens = search_tokens(filters.query.as_deref(), 5);
        let mut builder: QueryBuilder<MySql> = QueryBuilder::new("SELECT COUNT(*)");
        push_token_sources(&mut builder, &tokens);
        push_filters(&mut builder, &filters);
        let sql = builder.sql().as_str().to_owned();

        assert!(sql.contains("FROM (SELECT id AS story_id FROM stories WHERE MATCH"));
        assert!(sql.contains("UNION SELECT sc.story_id"));
        assert!(sql.contains("UNION SELECT st.story_id"));
        assert!(sql.contains("STRAIGHT_JOIN stories s ON s.id = m0.story_id"));
        // Two tokens are AND-ed by joining both sources.
        assert!(sql.contains("m1 ON m1.story_id = m0.story_id"));
        assert!(!sql.contains("OR EXISTS (SELECT 1 FROM story_categories sc JOIN categories c"));
    }

    /// The unfiltered listing keeps the plain `stories` source: no union is built for no token.
    #[test]
    fn a_listing_without_a_query_has_no_union() {
        let filters = StoryFilters::default();
        let mut builder: QueryBuilder<MySql> = QueryBuilder::new("SELECT COUNT(*)");
        push_token_sources(&mut builder, &search_tokens(None, 5));
        push_filters(&mut builder, &filters);
        let sql = builder.sql().as_str().to_owned();
        assert!(sql.starts_with("SELECT COUNT(*) FROM stories s WHERE"));
        assert!(!sql.contains("UNION"));
    }
}
