//! The audit log as the admin console reads it (ADR-116).
//!
//! The writers live in `repo::audit` next to the table; this module is the read side, so the router
//! does not reach into a repository — the layering rule the rest of the surface follows.

use kuytu_core::error::ApiError;
use sqlx::MySqlPool;

use crate::dto::moderation::AuditLogDto;
use crate::repo::audit as audit_repo;

/// One page of the log, with the number the same filters match.
///
/// `order` is a whitelisted clause built by [`crate::repo::audit::order_clause`], never user text:
/// a sort column that reached the SQL as a string would be an injection point.
pub async fn list(
    pool: &MySqlPool,
    action: Option<&str>,
    target_type: Option<&str>,
    skip: u64,
    limit: u64,
    order: &'static str,
) -> Result<(Vec<AuditLogDto>, i64), ApiError> {
    let filters = audit_repo::AuditFilters {
        action,
        target_type,
    };
    let rows = audit_repo::list_recent(pool, &filters, skip, limit, order)
        .await
        .map_err(ApiError::internal)?;
    let total = audit_repo::count(pool, &filters)
        .await
        .map_err(ApiError::internal)?;
    let items: Vec<AuditLogDto> = rows.iter().map(AuditLogDto::from_row).collect();
    Ok((items, total))
}
