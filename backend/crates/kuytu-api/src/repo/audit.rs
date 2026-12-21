//! The `audit_log` table: one row per administrative act worth remembering.
//!
//! The Python application funnels every writer through `app/services/audit.py::audit()`. This is
//! that single writer; a feature that needs an audit entry calls it rather than inserting a row.

use sqlx::{MySql, MySqlPool, QueryBuilder};

/// Record one administrative action.
///
/// `actor_id = 0` is normalised to `NULL`: the column references `users.id` and a missing actor
/// (a worker, a CLI run) must not invent a user row.
pub async fn create(
    pool: &MySqlPool,
    actor_id: i64,
    action: &str,
    target_type: &str,
    target_id: i64,
    details: &serde_json::Value,
) -> sqlx::Result<()> {
    let actor = if actor_id == 0 { None } else { Some(actor_id) };
    create_actor(pool, actor, None, action, target_type, target_id, details).await
}

/// One audit row for a human (`actor_id`) or a machine (`service_account_id`).
///
/// Exactly one of the two is set: an automated action is attributed to the service account and
/// never to a person, which is what the automation console reads.
pub async fn create_actor(
    pool: &MySqlPool,
    actor_id: Option<i64>,
    service_account_id: Option<i64>,
    action: &str,
    target_type: &str,
    target_id: i64,
    details: &serde_json::Value,
) -> sqlx::Result<()> {
    let mut conn = pool.acquire().await?;
    create_actor_conn(
        &mut conn,
        actor_id,
        service_account_id,
        action,
        target_type,
        target_id,
        details,
    )
    .await
}

/// The same write on a caller-supplied connection, so a CLI command can audit inside its own
/// transaction instead of beside it.
pub async fn create_actor_conn(
    conn: &mut sqlx::MySqlConnection,
    actor_id: Option<i64>,
    service_account_id: Option<i64>,
    action: &str,
    target_type: &str,
    target_id: i64,
    details: &serde_json::Value,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO audit_log (actor_id, service_account_id, action, target_type, target_id, \
         details, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(actor_id)
    .bind(service_account_id)
    .bind(action)
    .bind(target_type)
    .bind(target_id)
    .bind(serde_json::to_string(details).unwrap_or_else(|_| "{}".to_owned()))
    .bind(chrono::Utc::now().naive_utc())
    .execute(conn)
    .await
    .map(|_| ())
}

/// One audit row as the admin log reads it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AuditRow {
    pub id: i64,
    pub actor_id: Option<i64>,
    pub service_account_id: Option<i64>,
    pub action: String,
    pub target_type: String,
    pub target_id: i64,
    pub details: Option<String>,
    pub created_at: chrono::NaiveDateTime,
}

/// The orderings `/admin/audit-log` accepts. A whitelist: an unknown column is refused before any
/// SQL runs, exactly like the Python `sorting({...})` dependency.
///
/// **Every clause ends with `id` in the same direction, and that is load-bearing.** `created_at` is a
/// `datetime` — second precision — so every administrative act inside one second produces a **tie**,
/// and MySQL is free to return tied rows in any order. Measured 2026-12-03: a spec that set the
/// automation mode twice in a row read the *older* entry as the newest, because the two writes shared
/// a timestamp. The same tie makes `LIMIT/OFFSET` paging skip or repeat a row (ADR-130's shape), and
/// `id` is monotonic on an append-only table, so it is the correct tiebreaker for all four columns.
pub fn order_clause(column: &str, descending: bool) -> Option<&'static str> {
    let direction = if descending { "DESC" } else { "ASC" };
    match (column, direction) {
        ("id", "DESC") => Some("ORDER BY id DESC"),
        ("id", "ASC") => Some("ORDER BY id ASC"),
        ("created_at", "DESC") => Some("ORDER BY created_at DESC, id DESC"),
        ("created_at", "ASC") => Some("ORDER BY created_at ASC, id ASC"),
        ("action", "DESC") => Some("ORDER BY action DESC, id DESC"),
        ("action", "ASC") => Some("ORDER BY action ASC, id ASC"),
        ("actor_id", "DESC") => Some("ORDER BY actor_id DESC, id DESC"),
        ("actor_id", "ASC") => Some("ORDER BY actor_id ASC, id ASC"),
        _ => None,
    }
}

/// The audit-log filters, shared by the page query and its `COUNT(*)` (ADR-116).
#[derive(Debug, Default, Clone)]
pub struct AuditFilters<'a> {
    pub action: Option<&'a str>,
    pub target_type: Option<&'a str>,
}

/// Append the shared `WHERE` clauses for an audit query.
fn push_audit_filters(builder: &mut QueryBuilder<MySql>, filters: &AuditFilters<'_>) {
    if let Some(action) = filters.action {
        builder.push(" AND action = ");
        builder.push_bind(action.to_owned());
    }
    if let Some(target_type) = filters.target_type {
        builder.push(" AND target_type = ");
        builder.push_bind(target_type.to_owned());
    }
}

/// One page of audit rows, newest first by default.
pub async fn list_recent(
    pool: &MySqlPool,
    filters: &AuditFilters<'_>,
    skip: u64,
    limit: u64,
    order: &'static str,
) -> sqlx::Result<Vec<AuditRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        // `details` is a MySQL JSON column and sqlx will not decode it into a String.
        "SELECT id, actor_id, service_account_id, action, target_type, target_id, \
         CAST(details AS CHAR) AS details, created_at FROM audit_log WHERE 1 = 1",
    );
    push_audit_filters(&mut builder, filters);
    builder.push(" ");
    builder.push(order);
    builder.push(" LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<AuditRow>().fetch_all(pool).await
}

/// How many entries the same filters match — the log's "of N" (ADR-116).
///
/// This is the number that makes the audit log pageable at all: it is append-only and every
/// administrative act writes to it, so a page of 50 is always the *first* 50 of something bigger.
pub async fn count(pool: &MySqlPool, filters: &AuditFilters<'_>) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> =
        QueryBuilder::new("SELECT COUNT(*) FROM audit_log WHERE 1 = 1");
    push_audit_filters(&mut builder, filters);
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

#[cfg(test)]
mod tests {
    use super::order_clause;

    #[test]
    fn unknown_columns_have_no_clause() {
        assert!(order_clause("drop table", true).is_none());
        assert!(order_clause("id", true).is_some());
    }

    /// A tie on `created_at` (a second-precision column) must not decide the order. Every clause
    /// carries `id` in the same direction, so "newest first" means the same thing twice in a row.
    #[test]
    fn every_ordering_breaks_ties_by_id() {
        for column in ["created_at", "action", "actor_id"] {
            let descending = order_clause(column, true).expect(column);
            let ascending = order_clause(column, false).expect(column);
            assert!(
                descending.ends_with(", id DESC"),
                "{column} DESC cannot order two rows written in the same second: {descending}"
            );
            assert!(
                ascending.ends_with(", id ASC"),
                "{column} ASC cannot order two rows written in the same second: {ascending}"
            );
        }
        // `id` alone is already a total order.
        assert_eq!(order_clause("id", true), Some("ORDER BY id DESC"));
    }
}
