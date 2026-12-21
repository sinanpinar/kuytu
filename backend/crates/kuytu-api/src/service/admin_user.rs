//! Admin account actions that exist already: the role assignment.
//!
//! The rest of the directory (search, sanctions, detail) belongs to the moderation wave; this one
//! ships now because the `moderator` fixture — and therefore every staff-gated test — cannot exist
//! without it.

use kuytu_core::error::ApiError;
use serde_json::json;
use sqlx::MySqlPool;

use crate::dto::user::UserPublicDto;
use crate::repo::user as user_repo;

/// The four roles the schema allows. A pattern violation is a 422 naming `role`.
const ROLES: [&str; 4] = ["user", "author", "moderator", "admin"];

/// Role levels, highest wins. A role is only ever changeable by someone strictly above it.
fn level(role: &str) -> u8 {
    match role {
        "admin" => 3,
        "moderator" => 2,
        "author" => 1,
        _ => 0,
    }
}

/// Assign a new role to an account (admin only, audited).
///
/// The rules, in order of precedence, are the Python ones: an admin cannot change their own role
/// (no accidental self-demotion, no lockout), nobody can change the role of an account at or above
/// their own level, and setting the role an account already has is a no-op.
pub async fn change_role(
    pool: &MySqlPool,
    actor_id: i64,
    user_id: i64,
    role: &str,
) -> Result<UserPublicDto, ApiError> {
    if !ROLES.contains(&role) {
        return Err(ApiError::validation(
            "String should match pattern '^(user|author|moderator|admin)$'",
        )
        .with_field("role"));
    }
    let target = user_repo::get_by_id(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("User"))?;
    if target.id == actor_id {
        return Err(ApiError::forbidden("You cannot change your own role"));
    }
    let actor = user_repo::get_by_id(pool, actor_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::unauthorized("Invalid or expired token"))?;
    if level(&target.role) >= level(&actor.role) {
        return Err(ApiError::forbidden(
            "You cannot change the role of a user at or above your role",
        ));
    }
    if target.role == role {
        return Ok(UserPublicDto::from_row(&target));
    }

    user_repo::set_role(pool, user_id, role)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "user_role_change",
        "user",
        user_id,
        &json!({ "from": target.role, "to": role }),
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::notification::create(
        pool,
        user_id,
        "role_changed",
        None,
        None,
        &json!({ "from": target.role, "to": role }),
    )
    .await
    .map_err(ApiError::internal)?;
    let updated = user_repo::get_by_id(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("User"))?;
    Ok(UserPublicDto::from_row(&updated))
}
