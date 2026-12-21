//! The `users` row as the W1 endpoints read it.

use chrono::NaiveDateTime;
use sqlx::FromRow;

/// One account. `password_hash` is never serialised — it exists so the login path can verify it
/// and nothing else may touch it.
#[derive(Debug, Clone, FromRow)]
pub struct UserRow {
    pub id: i64,
    pub username: String,
    pub email: String,
    pub password_hash: String,
    pub display_name: Option<String>,
    pub biography: Option<String>,
    pub role: String,
    pub accept_terms_at: Option<NaiveDateTime>,
    pub terms_version: Option<String>,
    pub email_verified_at: Option<NaiveDateTime>,
    pub is_active: bool,
    pub is_shadow_banned: bool,
    pub suspended_until: Option<NaiveDateTime>,
    pub banned_at: Option<NaiveDateTime>,
    pub ban_reason: Option<String>,
    pub banned_by_id: Option<i64>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub deleted_at: Option<NaiveDateTime>,
}
