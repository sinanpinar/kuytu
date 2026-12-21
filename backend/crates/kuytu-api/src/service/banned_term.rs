//! Banned terms: the list a submission is checked against.

use kuytu_core::error::ApiError;
use serde_json::json;
use sqlx::MySqlPool;

use crate::dto::moderation::{BannedTermCreateRequest, BannedTermDto};
use crate::repo::banned_term as terms_repo;
use crate::service::validation::sanitize_line;

/// One page of terms, with the number the table holds.
pub async fn list(
    pool: &MySqlPool,
    skip: u64,
    limit: u64,
) -> Result<(Vec<BannedTermDto>, i64), ApiError> {
    let rows = terms_repo::list_paged(pool, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = terms_repo::count(pool).await.map_err(ApiError::internal)?;
    let items: Vec<BannedTermDto> = rows.iter().map(BannedTermDto::from_row).collect();
    Ok((items, total))
}

/// Add a term; a regex is compiled once so a broken pattern is refused at the moment it is saved
/// rather than on the next submission that would silently ignore it.
pub async fn add(
    pool: &MySqlPool,
    actor_id: i64,
    body: &BannedTermCreateRequest,
) -> Result<BannedTermDto, ApiError> {
    let term = sanitize_line(&body.term)
        .map_err(|message| ApiError::validation(message).with_field("term"))?;
    if term.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("term"),
        );
    }
    if term.chars().count() > 255 {
        return Err(
            ApiError::validation("String should have at most 255 characters").with_field("term"),
        );
    }
    if body.is_regex {
        regex::RegexBuilder::new(&term)
            .case_insensitive(true)
            .build()
            .map_err(|error| {
                ApiError::validation(format!("Invalid regular expression: {error}"))
                    .with_field("term")
            })?;
    }
    let row = terms_repo::create(pool, &term, body.is_regex, actor_id)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "banned_term_add",
        "banned_term",
        row.id,
        &json!({ "term": row.term, "is_regex": row.is_regex }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(BannedTermDto::from_row(&row))
}

/// Remove a term; a missing one is the documented 404.
pub async fn remove(pool: &MySqlPool, term_id: i64, actor_id: i64) -> Result<(), ApiError> {
    let existing = terms_repo::by_id(pool, term_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Banned term"))?;
    terms_repo::delete(pool, term_id)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "banned_term_remove",
        "banned_term",
        term_id,
        &json!({ "term": existing.term }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(())
}
