//! Profile reads.
//!
//! `GET /users/me` is the one endpoint that proves the authorization model: the account is read
//! from MySQL by the id the token names, so a banned or deleted account loses access immediately
//! instead of when its 15-minute token expires.

use kuytu_core::error::ApiError;
use sqlx::MySqlPool;

use crate::dto::user::UserResponseDto;
use crate::repo::user as user_repo;

/// The signed-in account's own profile.
///
/// A missing or soft-deleted row answers `401 Invalid or expired token`, which is what the Python
/// application does — the token is not "wrong", the account is gone.
pub async fn own_profile(pool: &MySqlPool, user_id: i64) -> Result<UserResponseDto, ApiError> {
    let row = user_repo::get_by_id(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|user| user.deleted_at.is_none())
        .ok_or_else(|| ApiError::unauthorized("Invalid or expired token"))?;
    Ok(UserResponseDto::from_row(&row))
}

/// Read a live account or answer the documented 404.
///
/// Shared by the social writes (a follow or a block names an account) and the public profile read,
/// so the sentence is written once.
pub async fn ensure_exists(
    pool: &MySqlPool,
    user_id: i64,
) -> Result<crate::model::user::UserRow, ApiError> {
    user_repo::get_by_id(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|user| user.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("User"))
}

/// A public profile: what another reader may see.
pub async fn public_profile(
    pool: &MySqlPool,
    user_id: i64,
) -> Result<crate::dto::user::UserPublicDto, ApiError> {
    let row = ensure_exists(pool, user_id).await?;
    Ok(crate::dto::user::UserPublicDto::from_row(&row))
}

/// Several public profiles in the order the ids arrived (followers/following lists).
pub async fn public_profiles(
    pool: &MySqlPool,
    ids: &[i64],
) -> Result<Vec<crate::dto::user::UserPublicDto>, ApiError> {
    let rows = user_repo::get_by_ids(pool, ids)
        .await
        .map_err(ApiError::internal)?;
    let by_id: std::collections::HashMap<i64, _> =
        rows.into_iter().map(|row| (row.id, row)).collect();
    Ok(ids
        .iter()
        .filter_map(|id| by_id.get(id))
        .map(crate::dto::user::UserPublicDto::from_row)
        .collect())
}
