//! The moderation queries: the review queue, reports, notes, reviews and the admin directory.
//!
//! The queue is "the case table joined to its case row, filtered by case state" — the same shape
//! for stories, chapters and reports. Without an `ai_status` filter it is exactly the
//! `pending_review` list; with one it also reaches decided cases, which the *Auto-decided* and *All*
//! tabs need.
//!
//! A case row that is missing must not disappear: every join is a `LEFT JOIN` with `COALESCE`, so a
//! target that predates its case still shows up as `unreviewed`.

use sqlx::{MySql, MySqlPool, QueryBuilder};

use crate::model::moderation::{NoteRow, ReportRow, ReviewRow};

/// The sort the queue accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueSort {
    /// Oldest submission first: the default, so nothing starves.
    Oldest,
    /// Newest first, which is what a busy queue's first page should show.
    Newest,
    /// High priority first, then oldest: a triage order rather than a time order.
    Priority,
}

impl QueueSort {
    /// Parse the documented values; anything else is `oldest`.
    pub fn parse(raw: Option<&str>) -> Self {
        match raw {
            Some("newest") => Self::Newest,
            Some("priority") => Self::Priority,
            _ => Self::Oldest,
        }
    }

    fn direction(self, column: &str) -> String {
        match self {
            Self::Oldest => format!("ORDER BY {column} ASC, id ASC"),
            Self::Newest => format!("ORDER BY {column} DESC, id DESC"),
            // `COALESCE` because the case row is optional; `high` sorts before `normal`.
            Self::Priority => format!(
                "ORDER BY CASE WHEN COALESCE(mc.priority, 'normal') = 'high' THEN 0 ELSE 1 END,                  {column} ASC, id ASC"
            ),
        }
    }
}

/// The queue filters.
#[derive(Debug, Default, Clone)]
pub struct QueueFilters {
    /// `None` = the default view (pending only); `Some("all")` = every case in scope.
    pub ai_status: Option<String>,
    pub priority: Option<String>,
    pub assigned_to: Option<i64>,
    pub unassigned: bool,
}

impl QueueFilters {
    /// `needs_human` is the only status whose member is the target's own status rather than the
    /// case row, so it is handled where the query is built.
    fn is_pending_only(&self) -> bool {
        self.ai_status.is_none()
    }
}

/// One story case in the queue, with everything a queue row shows.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StoryQueueRow {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub word_count: i64,
    pub submitted_at: Option<chrono::NaiveDateTime>,
    pub created_at: chrono::NaiveDateTime,
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub ai_human_agreed: Option<bool>,
    pub author_shadow_banned: bool,
    pub category_ids: Option<String>,
}

/// One chapter case in the queue.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ChapterQueueRow {
    pub id: i64,
    pub story_id: i64,
    pub title: String,
    pub status: String,
    pub word_count: i64,
    pub submitted_at: Option<chrono::NaiveDateTime>,
    pub created_at: chrono::NaiveDateTime,
    pub ai_status: String,
    pub priority: String,
    pub assigned_to_id: Option<i64>,
    pub resolved_by_id: Option<i64>,
    pub ai_human_agreed: Option<bool>,
    pub author_id: Option<i64>,
    pub author_shadow_banned: Option<bool>,
    pub story_title: Option<String>,
}

/// Append the shared case-state predicates for a queue on `alias`.
///
/// `pending_column` is the target's own status column: with no `ai_status` filter the queue is
/// "what needs a human now", which is `pending_review` for stories and chapters.
fn push_queue_filters(
    builder: &mut QueryBuilder<MySql>,
    filters: &QueueFilters,
    alias: &str,
    pending_column: Option<&str>,
) {
    if filters.is_pending_only() {
        if let Some(column) = pending_column {
            builder.push(format!(" AND {alias}.{column} = 'pending_review'"));
        }
    } else if let Some(status) = filters.ai_status.as_deref().filter(|s| *s != "all") {
        // `auto_decided` is the contract's summary tab, not a stored state (ADR-112).
        if status == "auto_decided" {
            builder.push(" AND mc.ai_status IN ('auto_approved', 'auto_rejected')");
        } else {
            builder.push(" AND mc.ai_status = ");
            builder.push_bind(status.to_owned());
        }
    }
    if let Some(priority) = filters.priority.as_deref() {
        builder.push(" AND COALESCE(mc.priority, 'normal') = ");
        builder.push_bind(priority.to_owned());
    }
    if filters.unassigned {
        builder.push(" AND mc.assigned_to_id IS NULL");
    } else if let Some(assignee) = filters.assigned_to {
        builder.push(" AND mc.assigned_to_id = ");
        builder.push_bind(assignee);
    }
}

/// One page of the story queue.
pub async fn story_queue(
    pool: &MySqlPool,
    filters: &QueueFilters,
    sort: QueueSort,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<StoryQueueRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "SELECT s.id, s.author_id, s.title, s.description, s.status, s.word_count, \
         s.submitted_at, s.created_at, \
         COALESCE(mc.ai_status, 'unreviewed') AS ai_status, \
         COALESCE(mc.priority, 'normal') AS priority, \
         mc.assigned_to_id, mc.resolved_by_id, mc.ai_human_agreed, \
         COALESCE(u.is_shadow_banned, 0) AS author_shadow_banned, \
         (SELECT GROUP_CONCAT(sc.category_id ORDER BY sc.category_id) FROM story_categories sc \
          WHERE sc.story_id = s.id) AS category_ids \
         FROM stories s \
         LEFT JOIN moderation_cases mc ON mc.target_type = 'story' AND mc.target_id = s.id \
         LEFT JOIN users u ON u.id = s.author_id \
         WHERE s.deleted_at IS NULL",
    );
    push_queue_filters(&mut builder, filters, "s", Some("status"));
    builder.push(" ");
    builder.push(sort.direction("s.submitted_at"));
    builder.push(" LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder
        .build_query_as::<StoryQueueRow>()
        .fetch_all(pool)
        .await
}

/// How many story cases the same filters match.
pub async fn story_queue_total(pool: &MySqlPool, filters: &QueueFilters) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "SELECT COUNT(*) FROM stories s \
         LEFT JOIN moderation_cases mc ON mc.target_type = 'story' AND mc.target_id = s.id \
         WHERE s.deleted_at IS NULL",
    );
    push_queue_filters(&mut builder, filters, "s", Some("status"));
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// One page of the chapter queue.
pub async fn chapter_queue(
    pool: &MySqlPool,
    filters: &QueueFilters,
    sort: QueueSort,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<ChapterQueueRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "SELECT c.id, c.story_id, c.title, c.status, c.word_count, c.submitted_at, \
         c.created_at, \
         COALESCE(mc.ai_status, 'unreviewed') AS ai_status, \
         COALESCE(mc.priority, 'normal') AS priority, \
         mc.assigned_to_id, mc.resolved_by_id, mc.ai_human_agreed, \
         s.author_id, u.is_shadow_banned AS author_shadow_banned, s.title AS story_title \
         FROM chapters c \
         LEFT JOIN moderation_cases mc ON mc.target_type = 'chapter' AND mc.target_id = c.id \
         LEFT JOIN stories s ON s.id = c.story_id \
         LEFT JOIN users u ON u.id = s.author_id \
         WHERE c.deleted_at IS NULL",
    );
    push_queue_filters(&mut builder, filters, "c", Some("status"));
    builder.push(" ");
    builder.push(sort.direction("c.submitted_at"));
    builder.push(" LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder
        .build_query_as::<ChapterQueueRow>()
        .fetch_all(pool)
        .await
}

/// How many chapter cases the same filters match.
pub async fn chapter_queue_total(pool: &MySqlPool, filters: &QueueFilters) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "SELECT COUNT(*) FROM chapters c \
         LEFT JOIN moderation_cases mc ON mc.target_type = 'chapter' AND mc.target_id = c.id \
         WHERE c.deleted_at IS NULL",
    );
    push_queue_filters(&mut builder, filters, "c", Some("status"));
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// `{ai_status: count}` over the story cases the queue can show.
pub async fn story_queue_counts(pool: &MySqlPool) -> sqlx::Result<Vec<(String, i64)>> {
    sqlx::query_as(
        "SELECT COALESCE(mc.ai_status, 'unreviewed') AS status, COUNT(*) FROM stories s \
         LEFT JOIN moderation_cases mc ON mc.target_type = 'story' AND mc.target_id = s.id \
         WHERE s.deleted_at IS NULL \
         GROUP BY COALESCE(mc.ai_status, 'unreviewed')",
    )
    .fetch_all(pool)
    .await
}

/// The chapter counterpart of [`story_queue_counts`].
pub async fn chapter_queue_counts(pool: &MySqlPool) -> sqlx::Result<Vec<(String, i64)>> {
    sqlx::query_as(
        "SELECT COALESCE(mc.ai_status, 'unreviewed') AS status, COUNT(*) FROM chapters c \
         LEFT JOIN moderation_cases mc ON mc.target_type = 'chapter' AND mc.target_id = c.id \
         WHERE c.deleted_at IS NULL \
         GROUP BY COALESCE(mc.ai_status, 'unreviewed')",
    )
    .fetch_all(pool)
    .await
}

/// The report counterpart, summed over the three kinds.
pub async fn report_queue_counts(pool: &MySqlPool) -> sqlx::Result<Vec<(String, i64)>> {
    sqlx::query_as(
        "SELECT COALESCE(mc.ai_status, 'unreviewed') AS status, COUNT(*) FROM reports r \
         LEFT JOIN moderation_cases mc ON mc.target_type = 'report' AND mc.target_id = r.id \
         GROUP BY COALESCE(mc.ai_status, 'unreviewed')",
    )
    .fetch_all(pool)
    .await
}

// ── Reports ────────────────────────────────────────────────────────────────

/// One report by id, of one kind.
pub async fn report(pool: &MySqlPool, kind: &str, id: i64) -> sqlx::Result<Option<ReportRow>> {
    let sql = format!(
        "SELECT {} FROM reports r{} WHERE r.id = ? AND r.kind = ?",
        ReportRow::COLUMNS,
        ReportRow::CASE_JOIN
    );
    sqlx::query_as::<_, ReportRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(kind)
        .fetch_optional(pool)
        .await
}

/// One page of reports of one kind, newest first.
/// The filters the triage lists and the report queue share (ADR-112).
///
/// Every value is either **bound** or a fixed SQL fragment; nothing from the query string is ever
/// interpolated. `chapter_id` is the one that looks like a column and is not: a chapter is a report
/// *target* (`target_type = 'chapter'`, `target_id` is the chapter), which is what
/// `idx_reports_target` indexes.
#[derive(Debug, Default, Clone)]
pub struct ReportFilters {
    /// The report's own lifecycle (`open`, `resolved`, …), not the case state.
    pub status: Option<String>,
    pub target_type: Option<String>,
    pub chapter_id: Option<i64>,
    /// The case state; `None` and `Some("all")` both mean "every state".
    pub ai_status: Option<String>,
    pub priority: Option<String>,
    pub assigned_to: Option<i64>,
    pub unassigned: bool,
}

/// Append the shared `WHERE` clauses for a report query.
fn push_report_filters(builder: &mut QueryBuilder<MySql>, filters: &ReportFilters) {
    if let Some(status) = filters.status.as_deref() {
        builder.push(" AND r.status = ");
        builder.push_bind(status.to_owned());
    }
    if let Some(target_type) = filters.target_type.as_deref() {
        builder.push(" AND r.target_type = ");
        builder.push_bind(target_type.to_owned());
    }
    if let Some(chapter_id) = filters.chapter_id {
        builder.push(" AND r.target_type = 'chapter' AND r.target_id = ");
        builder.push_bind(chapter_id);
    }
    if let Some(ai_status) = filters.ai_status.as_deref().filter(|value| *value != "all") {
        // `auto_decided` is not a stored state: it is the tab that summarises both automated
        // outcomes, exactly as `QueueCountsDto::auto_decided` does (ADR-112).
        if ai_status == "auto_decided" {
            builder.push(
                " AND COALESCE(mc.ai_status, 'unreviewed') IN ('auto_approved', 'auto_rejected')",
            );
        } else {
            builder.push(" AND COALESCE(mc.ai_status, 'unreviewed') = ");
            builder.push_bind(ai_status.to_owned());
        }
    }
    if let Some(priority) = filters.priority.as_deref() {
        builder.push(" AND COALESCE(mc.priority, 'normal') = ");
        builder.push_bind(priority.to_owned());
    }
    if filters.unassigned {
        builder.push(" AND mc.assigned_to_id IS NULL");
    } else if let Some(assignee) = filters.assigned_to {
        builder.push(" AND mc.assigned_to_id = ");
        builder.push_bind(assignee);
    }
}

/// One page of reports, across one kind or all three (`kind = None`).
pub async fn reports(
    pool: &MySqlPool,
    kind: Option<&str>,
    filters: &ReportFilters,
    sort: QueueSort,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<ReportRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(format!(
        "SELECT {} FROM reports r{} WHERE 1 = 1",
        ReportRow::COLUMNS,
        ReportRow::CASE_JOIN
    ));
    if let Some(kind) = kind {
        builder.push(" AND r.kind = ");
        builder.push_bind(kind.to_owned());
    }
    push_report_filters(&mut builder, filters);
    builder.push(" ");
    builder.push(sort.direction("r.created_at"));
    builder.push(" LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<ReportRow>().fetch_all(pool).await
}

/// How many reports the same filters match — the number the queue reports as `total`.
pub async fn reports_total(
    pool: &MySqlPool,
    kind: Option<&str>,
    filters: &ReportFilters,
) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "SELECT COUNT(*) FROM reports r LEFT JOIN moderation_cases mc \
                           ON mc.target_type = 'report' AND mc.target_id = r.id WHERE 1 = 1",
    );
    if let Some(kind) = kind {
        builder.push(" AND r.kind = ");
        builder.push_bind(kind.to_owned());
    }
    push_report_filters(&mut builder, filters);
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// Insert a report and give it a case row, in one transaction.
#[allow(clippy::too_many_arguments)]
pub async fn create_report(
    pool: &MySqlPool,
    kind: &str,
    // `None` for an anonymous copyright notice (F-96); a CHECK constraint keeps that to `copyright`.
    reporter_id: Option<i64>,
    target_type: &str,
    target_id: i64,
    story_id: Option<i64>,
    policy_clause: Option<&str>,
    reason: Option<&str>,
    full_name: Option<&str>,
    contact_email: Option<&str>,
    copyright_work: Option<&str>,
    good_faith_statement: Option<&str>,
    signature: Option<&str>,
    report_type: Option<&str>,
    description: Option<&str>,
) -> sqlx::Result<i64> {
    let now = chrono::Utc::now().naive_utc();
    let mut tx = pool.begin().await?;
    let result = sqlx::query(
        "INSERT INTO reports (kind, reporter_id, target_type, target_id, story_id, status, \
         policy_clause, reason, full_name, contact_email, copyright_work, good_faith_statement, \
         signature, report_type, description, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, 'open', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(kind)
    .bind(reporter_id)
    .bind(target_type)
    .bind(target_id)
    .bind(story_id)
    .bind(policy_clause)
    .bind(reason)
    .bind(full_name)
    .bind(contact_email)
    .bind(copyright_work)
    .bind(good_faith_statement)
    .bind(signature)
    .bind(report_type)
    .bind(description)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    let id = result.last_insert_id() as i64;
    crate::repo::case::ensure(&mut tx, "report", id).await?;
    tx.commit().await?;
    Ok(id)
}

/// Advance a report's own lifecycle (`status`, `resolution_note`).
pub async fn update_report(
    pool: &MySqlPool,
    id: i64,
    status: Option<&str>,
    resolution_note: Option<&str>,
) -> sqlx::Result<Option<ReportRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("UPDATE reports SET ");
    let mut separated = builder.separated(", ");
    if let Some(status) = status {
        separated.push("status = ");
        separated.push_bind_unseparated(status.to_owned());
    }
    if let Some(note) = resolution_note {
        separated.push("resolution_note = ");
        separated.push_bind_unseparated(note.to_owned());
    }
    separated.push_unseparated(", updated_at = ");
    separated.push_bind_unseparated(chrono::Utc::now().naive_utc());
    builder.push(" WHERE id = ");
    builder.push_bind(id);
    builder.build().execute(pool).await?;
    report_any_kind(pool, id).await
}

/// One report by id, whatever its kind (used by the update path, which does not filter).
pub async fn report_any_kind(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<ReportRow>> {
    let sql = format!(
        "SELECT {} FROM reports r{} WHERE r.id = ?",
        ReportRow::COLUMNS,
        ReportRow::CASE_JOIN
    );
    sqlx::query_as::<_, ReportRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await
}

// ── Notes and reviews ──────────────────────────────────────────────────────

/// Insert a note on a case.
#[allow(clippy::too_many_arguments)]
pub async fn create_note(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    report_kind: Option<&str>,
    kind: &str,
    body: &str,
    author_user_id: Option<i64>,
) -> sqlx::Result<NoteRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO moderation_notes (target_type, target_id, report_kind, kind, body, \
         author_user_id, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(target_type)
    .bind(target_id)
    .bind(report_kind)
    .bind(kind)
    .bind(body)
    .bind(author_user_id)
    .bind(now)
    .execute(pool)
    .await?;
    note(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// One note by id.
pub async fn note(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<NoteRow>> {
    sqlx::query_as::<_, NoteRow>(
        "SELECT id, target_type, target_id, report_kind, kind, body, author_user_id, \
         service_account_id, created_at FROM moderation_notes WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// The notes of one case, oldest first.
pub async fn notes_for(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    kind: Option<&str>,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<NoteRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "SELECT id, target_type, target_id, report_kind, kind, body, author_user_id,          service_account_id, created_at FROM moderation_notes          WHERE target_type = ",
    );
    builder.push_bind(target_type.to_owned());
    builder.push(" AND target_id = ");
    builder.push_bind(target_id);
    if let Some(kind) = kind {
        builder.push(" AND kind = ");
        builder.push_bind(kind.to_owned());
    }
    builder.push(" ORDER BY created_at ASC, id ASC LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<NoteRow>().fetch_all(pool).await
}

/// The full review payload `POST /moderation/reviews` stores.
#[derive(Debug, Default, Clone)]
pub struct NewReview<'a> {
    pub target_type: &'a str,
    pub target_id: i64,
    pub report_kind: Option<&'a str>,
    pub submission_revision: Option<i64>,
    pub source: &'a str,
    pub decision: &'a str,
    pub automated: bool,
    pub priority: &'a str,
    pub confidence: Option<f64>,
    pub summary: Option<&'a str>,
    pub reasons: &'a [serde_json::Value],
    pub checks: &'a [serde_json::Value],
    pub uncertainty_reason: Option<&'a str>,
    pub error_detail: Option<&'a str>,
    pub workflow_execution_id: Option<&'a str>,
    pub actor_user_id: Option<i64>,
    pub service_account_id: Option<i64>,
}

impl NewReview<'_> {
    /// `{target_type}:{target_id}:{revision}:{source}` — the idempotency key.
    pub fn dedupe_key(&self) -> String {
        format!(
            "{}:{}:{}:{}",
            self.target_type,
            self.target_id,
            self.submission_revision.unwrap_or(0),
            self.source
        )
    }
}

/// Insert a review decision.
///
/// `dedupe_key` is `{target_type}:{target_id}:{revision}:{source}`, so a retried automation run
/// cannot record the same decision twice; the insert is `INSERT IGNORE` on that unique column and
/// `None` means "this exact review already exists".
pub async fn create_review(
    pool: &MySqlPool,
    review: &NewReview<'_>,
) -> sqlx::Result<Option<ReviewRow>> {
    let now = chrono::Utc::now().naive_utc();
    let dedupe_key = review.dedupe_key();
    let reasons = serde_json::to_string(review.reasons).unwrap_or_else(|_| "[]".to_owned());
    let checks = serde_json::to_string(review.checks).unwrap_or_else(|_| "[]".to_owned());
    let result = sqlx::query(
        "INSERT IGNORE INTO moderation_reviews (target_type, target_id, report_kind,          submission_revision, source, decision, automated, priority, confidence, summary,          reasons, checks, uncertainty_reason, error_detail, workflow_execution_id,          actor_user_id, service_account_id, dedupe_key, created_at)          VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(review.target_type)
    .bind(review.target_id)
    .bind(review.report_kind)
    .bind(review.submission_revision)
    .bind(review.source)
    .bind(review.decision)
    .bind(review.automated)
    .bind(review.priority)
    .bind(review.confidence)
    .bind(review.summary)
    .bind(reasons)
    .bind(checks)
    .bind(review.uncertainty_reason)
    .bind(review.error_detail)
    .bind(review.workflow_execution_id)
    .bind(review.actor_user_id)
    .bind(review.service_account_id)
    .bind(&dedupe_key)
    .bind(now)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Ok(None);
    }
    let sql = format!(
        "SELECT {} FROM moderation_reviews WHERE id = ?",
        ReviewRow::COLUMNS
    );
    sqlx::query_as::<_, ReviewRow>(sqlx::AssertSqlSafe(sql))
        .bind(result.last_insert_id() as i64)
        .fetch_optional(pool)
        .await
}

/// One review by its idempotency key, whether or not it may still be applied.
pub async fn review_by_dedupe(
    pool: &MySqlPool,
    dedupe_key: &str,
) -> sqlx::Result<Option<ReviewRow>> {
    let sql = format!(
        "SELECT {} FROM moderation_reviews WHERE dedupe_key = ?",
        ReviewRow::COLUMNS
    );
    sqlx::query_as::<_, ReviewRow>(sqlx::AssertSqlSafe(sql))
        .bind(dedupe_key)
        .fetch_optional(pool)
        .await
}

/// Every review of one case, newest first (the case page timeline).
pub async fn review_timeline(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    limit: u64,
) -> sqlx::Result<Vec<ReviewRow>> {
    let sql = format!(
        "SELECT {} FROM moderation_reviews WHERE target_type = ? AND target_id = ?          ORDER BY created_at DESC, id DESC LIMIT ?",
        ReviewRow::COLUMNS
    );
    sqlx::query_as::<_, ReviewRow>(sqlx::AssertSqlSafe(sql))
        .bind(target_type)
        .bind(target_id)
        .bind(limit)
        .fetch_all(pool)
        .await
}

/// The most recent review of a case, for the queue summary.
pub async fn latest_review(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
) -> sqlx::Result<Option<ReviewRow>> {
    let sql = format!(
        "SELECT {} FROM moderation_reviews WHERE target_type = ? AND target_id = ? \
         ORDER BY created_at DESC, id DESC LIMIT 1",
        ReviewRow::COLUMNS
    );
    sqlx::query_as::<_, ReviewRow>(sqlx::AssertSqlSafe(sql))
        .bind(target_type)
        .bind(target_id)
        .fetch_optional(pool)
        .await
}

/// Insert a note attributed to a human or a service account.
#[allow(clippy::too_many_arguments)]
pub async fn create_note_with_account(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    report_kind: Option<&str>,
    kind: &str,
    body: &str,
    author_user_id: Option<i64>,
    service_account_id: Option<i64>,
) -> sqlx::Result<NoteRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO moderation_notes (target_type, target_id, report_kind, kind, body, \
         author_user_id, service_account_id, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(target_type)
    .bind(target_id)
    .bind(report_kind)
    .bind(kind)
    .bind(body)
    .bind(author_user_id)
    .bind(service_account_id)
    .bind(now)
    .execute(pool)
    .await?;
    note(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// How many content reports target one user (the author-history counter).
pub async fn reports_against_user(pool: &MySqlPool, user_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM reports WHERE kind = 'content' AND target_type = 'user' \
         AND target_id = ?",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
}
