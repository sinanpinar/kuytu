//! User wire shapes.
//!
//! `UserPublic` is the profile embedded in a token response; `UserResponse` is `GET /users/me`
//! and adds the private fields. The field order below is the order the Python response uses.

use chrono::NaiveDateTime;
use serde::Serialize;
use utoipa::ToSchema;

use crate::dto::common::{iso, iso_opt};
use crate::model::user::UserRow;

/// Public profile: what another reader may see, and what a session carries.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UserPublicDto {
    pub id: i64,
    pub username: String,
    pub display_name: Option<String>,
    pub biography: Option<String>,
    pub role: String,
    /// ISO-8601 without an offset; Pydantic's `datetime.isoformat()`.
    pub created_at: String,
}

impl UserPublicDto {
    pub fn from_row(row: &UserRow) -> Self {
        Self {
            id: row.id,
            username: row.username.clone(),
            display_name: row.display_name.clone(),
            biography: row.biography.clone(),
            role: row.role.clone(),
            created_at: iso(row.created_at),
        }
    }
}

/// Own profile: `UserPublic` plus the private columns.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UserResponseDto {
    pub id: i64,
    pub username: String,
    pub display_name: Option<String>,
    pub biography: Option<String>,
    pub role: String,
    pub created_at: String,
    pub email: String,
    pub email_verified_at: Option<String>,
    pub is_active: bool,
    pub is_shadow_banned: bool,
}

impl UserResponseDto {
    pub fn from_row(row: &UserRow) -> Self {
        Self {
            id: row.id,
            username: row.username.clone(),
            display_name: row.display_name.clone(),
            biography: row.biography.clone(),
            role: row.role.clone(),
            created_at: iso(row.created_at),
            email: row.email.clone(),
            email_verified_at: iso_opt(row.email_verified_at),
            is_active: row.is_active,
            is_shadow_banned: row.is_shadow_banned,
        }
    }
}

/// The account state a login decision needs. Kept separate from the wire shapes so the
/// suspension/banned checks read exactly the columns they care about.
#[derive(Debug, Clone)]
pub struct AccountState {
    pub is_active: bool,
    pub banned_at: Option<NaiveDateTime>,
    pub suspended_until: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
}

/// One row of the admin directory: the public profile plus the moderation state.
#[derive(Debug, Serialize, ToSchema)]
pub struct UserAdminDto {
    pub id: i64,
    pub username: String,
    pub display_name: Option<String>,
    pub biography: Option<String>,
    pub role: String,
    pub created_at: String,
    pub email: String,
    pub is_active: bool,
    pub is_shadow_banned: bool,
    pub banned_at: Option<String>,
    pub suspended_until: Option<String>,
}

impl UserAdminDto {
    pub fn from_row(row: &crate::model::user::UserRow) -> Self {
        Self {
            id: row.id,
            username: row.username.clone(),
            display_name: row.display_name.clone(),
            biography: row.biography.clone(),
            role: row.role.clone(),
            created_at: iso(row.created_at),
            email: row.email.clone(),
            is_active: row.is_active,
            is_shadow_banned: row.is_shadow_banned,
            banned_at: iso_opt(row.banned_at),
            suspended_until: iso_opt(row.suspended_until),
        }
    }
}
