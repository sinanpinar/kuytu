//! The `users` table.
//!
//! Three literal statements rather than one built from a condition string: sqlx 0.9 refuses a
//! dynamically assembled query (`SqlSafeStr`), and repeating sixteen column names is a cheaper
//! price than an injection surface.

use sqlx::{MySql, MySqlPool, QueryBuilder};

use crate::model::user::UserRow;

/// By e-mail address, case-insensitively — the column holds a lower-cased address, so the value
/// is lowered here exactly like `UserRepository.get_by_email`.
pub async fn get_by_email(pool: &MySqlPool, email: &str) -> sqlx::Result<Option<UserRow>> {
    sqlx::query_as::<_, UserRow>(
        "SELECT id, username, email, password_hash, display_name, biography, role, \
         accept_terms_at, terms_version, email_verified_at, is_active, is_shadow_banned, \
         suspended_until, banned_at, ban_reason, banned_by_id, created_at, updated_at, deleted_at \
         FROM users WHERE email = ?",
    )
    .bind(email.to_lowercase())
    .fetch_optional(pool)
    .await
}

/// By username (exact, case-sensitive — usernames are unique and stored as typed).
pub async fn get_by_username(pool: &MySqlPool, username: &str) -> sqlx::Result<Option<UserRow>> {
    sqlx::query_as::<_, UserRow>(
        "SELECT id, username, email, password_hash, display_name, biography, role, \
         accept_terms_at, terms_version, email_verified_at, is_active, is_shadow_banned, \
         suspended_until, banned_at, ban_reason, banned_by_id, created_at, updated_at, deleted_at \
         FROM users WHERE username = ?",
    )
    .bind(username)
    .fetch_optional(pool)
    .await
}

/// By primary key.
pub async fn get_by_id(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<UserRow>> {
    sqlx::query_as::<_, UserRow>(
        "SELECT id, username, email, password_hash, display_name, biography, role, \
         accept_terms_at, terms_version, email_verified_at, is_active, is_shadow_banned, \
         suspended_until, banned_at, ban_reason, banned_by_id, created_at, updated_at, deleted_at \
         FROM users WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Does an address already belong to an account? Case-insensitive, like `get_by_email`.
pub async fn email_exists(pool: &MySqlPool, email: &str) -> sqlx::Result<bool> {
    let found: Option<i64> = sqlx::query_scalar("SELECT id FROM users WHERE email = ?")
        .bind(email.to_lowercase())
        .fetch_optional(pool)
        .await?;
    Ok(found.is_some())
}

/// Is a username already taken?
pub async fn username_exists(pool: &MySqlPool, username: &str) -> sqlx::Result<bool> {
    let found: Option<i64> = sqlx::query_scalar("SELECT id FROM users WHERE username = ?")
        .bind(username)
        .fetch_optional(pool)
        .await?;
    Ok(found.is_some())
}

/// The columns a new account needs. A struct rather than eight positional arguments, so a
/// caller cannot swap `email` and `username` by accident.
pub struct NewUser<'a> {
    pub username: &'a str,
    pub email: &'a str,
    pub password_hash: &'a str,
    pub accept_terms_at: chrono::NaiveDateTime,
    pub terms_version: &'a str,
    pub display_name: Option<&'a str>,
}

/// Insert one account and return it.
///
/// `email_verified_at` is set here because the caller reached this point through a code that was
/// mailed to the address: the row is created only after the address proved itself (ADR-020).
pub async fn create(pool: &MySqlPool, new: &NewUser<'_>) -> sqlx::Result<UserRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO users (username, email, password_hash, display_name, role, \
         accept_terms_at, terms_version, email_verified_at, is_active, is_shadow_banned, \
         created_at, updated_at) \
         VALUES (?, ?, ?, ?, 'user', ?, ?, ?, 1, 0, ?, ?)",
    )
    .bind(new.username)
    .bind(new.email.to_lowercase())
    .bind(new.password_hash)
    .bind(new.display_name)
    .bind(new.accept_terms_at)
    .bind(new.terms_version)
    .bind(now)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;

    let id = result.last_insert_id() as i64;
    get_by_id(pool, id)
        .await?
        .ok_or_else(|| sqlx::Error::RowNotFound)
}

/// Insert a staff account created outside the registration flow (`kuytu-admin create-admin`).
///
/// The registration path cannot create the first admin (assigning a role needs an admin), so the
/// bootstrap command writes the row directly. `email_verified_at` is left NULL on purpose: staff
/// are exempt from the verification write gate, and inventing a verification would claim a mailbox
/// proved itself when nothing did.
pub async fn create_staff(
    pool: &MySqlPool,
    username: &str,
    email: &str,
    password_hash: &str,
    role: &str,
) -> sqlx::Result<UserRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO users (username, email, password_hash, role, is_active, \
         is_shadow_banned, created_at, updated_at) \
         VALUES (?, ?, ?, ?, 1, 0, ?, ?)",
    )
    .bind(username)
    .bind(email.to_lowercase())
    .bind(password_hash)
    .bind(role)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;

    let id = result.last_insert_id() as i64;
    get_by_id(pool, id)
        .await?
        .ok_or_else(|| sqlx::Error::RowNotFound)
}

/// Replace the password hash of one account.
pub async fn update_password(pool: &MySqlPool, id: i64, password_hash: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE users SET password_hash = ?, updated_at = ? WHERE id = ?")
        .bind(password_hash)
        .bind(chrono::Utc::now().naive_utc())
        .bind(id)
        .execute(pool)
        .await
        .map(|_| ())
}

/// Change the address and mark it verified in one statement: the caller only reaches here after
/// the new address answered with the code that was mailed to it.
pub async fn update_email(pool: &MySqlPool, id: i64, email: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE users SET email = ?, email_verified_at = ?, updated_at = ? WHERE id = ?")
        .bind(email.to_lowercase())
        .bind(chrono::Utc::now().naive_utc())
        .bind(chrono::Utc::now().naive_utc())
        .bind(id)
        .execute(pool)
        .await
        .map(|_| ())
}

/// Assign a role. Authorization is the caller's business; this only writes the column.
pub async fn set_role(pool: &MySqlPool, id: i64, role: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE users SET role = ?, updated_at = ? WHERE id = ?")
        .bind(role)
        .bind(chrono::Utc::now().naive_utc())
        .bind(id)
        .execute(pool)
        .await
        .map(|_| ())
}

/// Several accounts by id, for the follower/following lists.
///
/// One query for the page instead of one per row; the caller keeps the order it asked for.
pub async fn get_by_ids(pool: &MySqlPool, ids: &[i64]) -> sqlx::Result<Vec<UserRow>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut builder: sqlx::QueryBuilder<sqlx::MySql> = sqlx::QueryBuilder::new(
        "SELECT id, username, email, password_hash, display_name, biography, role, \
         accept_terms_at, terms_version, email_verified_at, is_active, is_shadow_banned, \
         suspended_until, banned_at, ban_reason, banned_by_id, created_at, updated_at, deleted_at FROM users WHERE id IN (",
    );
    let mut separated = builder.separated(", ");
    for id in ids {
        separated.push_bind(*id);
    }
    separated.push_unseparated(")");
    builder.build_query_as::<UserRow>().fetch_all(pool).await
}

/// Update the editable profile fields. `None` leaves a column alone.
pub async fn update_profile(
    pool: &MySqlPool,
    id: i64,
    display_name: Option<Option<&str>>,
    biography: Option<Option<&str>>,
) -> sqlx::Result<()> {
    let mut builder: sqlx::QueryBuilder<sqlx::MySql> = sqlx::QueryBuilder::new("UPDATE users SET ");
    let mut separated = builder.separated(", ");
    if let Some(value) = display_name {
        separated.push("display_name = ");
        separated.push_bind_unseparated(value.map(str::to_owned));
    }
    if let Some(value) = biography {
        separated.push("biography = ");
        separated.push_bind_unseparated(value.map(str::to_owned));
    }
    separated.push_unseparated(", updated_at = ");
    separated.push_bind_unseparated(chrono::Utc::now().naive_utc());
    builder.push(" WHERE id = ");
    builder.push_bind(id);
    builder.build().execute(pool).await.map(|_| ())
}

/// The columns a sanction may change. `None` = leave alone, `Some(None)` = clear.
#[derive(Debug, Default)]
pub struct Sanction {
    pub banned_at: Option<Option<chrono::NaiveDateTime>>,
    pub ban_reason: Option<Option<String>>,
    pub banned_by_id: Option<Option<i64>>,
    pub suspended_until: Option<Option<chrono::NaiveDateTime>>,
    pub is_active: Option<bool>,
    pub is_shadow_banned: Option<bool>,
}

/// Apply a sanction to one account.
///
/// A ban also makes an already signed-in account unusable: the token check re-reads this row on
/// every request, so no session survives the decision.
pub async fn apply_sanction(pool: &MySqlPool, id: i64, sanction: &Sanction) -> sqlx::Result<()> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("UPDATE users SET ");
    {
        let mut separated = builder.separated(", ");
        if let Some(value) = sanction.banned_at {
            separated.push("banned_at = ");
            separated.push_bind_unseparated(value);
        }
        if let Some(value) = &sanction.ban_reason {
            separated.push("ban_reason = ");
            separated.push_bind_unseparated(value.clone());
        }
        if let Some(value) = sanction.banned_by_id {
            separated.push("banned_by_id = ");
            separated.push_bind_unseparated(value);
        }
        if let Some(value) = sanction.suspended_until {
            separated.push("suspended_until = ");
            separated.push_bind_unseparated(value);
        }
        if let Some(value) = sanction.is_active {
            separated.push("is_active = ");
            separated.push_bind_unseparated(value);
        }
        if let Some(value) = sanction.is_shadow_banned {
            separated.push("is_shadow_banned = ");
            separated.push_bind_unseparated(value);
        }
        separated.push_unseparated(", updated_at = ");
        separated.push_bind_unseparated(chrono::Utc::now().naive_utc());
    }
    builder.push(" WHERE id = ");
    builder.push_bind(id);
    builder.build().execute(pool).await?;

    // No session table to clear: sessions live in Redis, and a ban is enforced on every request
    // because `VerifiedUser` re-reads the account (a live token stops working immediately).
    Ok(())
}

/// The admin directory filters.
#[derive(Debug, Default, Clone)]
pub struct DirectoryFilters {
    pub query: Option<String>,
    pub role: Option<String>,
    /// `active` | `banned` | `suspended` | `shadow_banned`.
    pub status: Option<String>,
}

/// Append the directory predicates shared by the page and its count.
fn push_directory_filters(
    builder: &mut QueryBuilder<MySql>,
    filters: &DirectoryFilters,
    now: chrono::NaiveDateTime,
) {
    builder.push(" WHERE deleted_at IS NULL");
    if let Some(query) = filters
        .query
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
    {
        let like = format!("%{query}%");
        builder.push(" AND (username LIKE ");
        builder.push_bind(like.clone());
        builder.push(" OR email LIKE ");
        builder.push_bind(like.clone());
        builder.push(" OR display_name LIKE ");
        builder.push_bind(like);
        builder.push(")");
    }
    if let Some(role) = filters.role.as_deref() {
        builder.push(" AND role = ");
        builder.push_bind(role.to_owned());
    }
    match filters.status.as_deref() {
        Some("active") => {
            builder.push(
                " AND is_active = 1 AND banned_at IS NULL AND is_shadow_banned = 0 \
                 AND (suspended_until IS NULL OR suspended_until <= ",
            );
            builder.push_bind(now);
            builder.push(")");
        }
        Some("banned") => {
            builder.push(" AND banned_at IS NOT NULL");
        }
        Some("suspended") => {
            builder.push(" AND suspended_until IS NOT NULL AND suspended_until > ");
            builder.push_bind(now);
        }
        Some("shadow_banned") => {
            builder.push(" AND is_shadow_banned = 1");
        }
        _ => {}
    }
}

/// One page of the admin directory.
pub async fn directory(
    pool: &MySqlPool,
    filters: &DirectoryFilters,
    sort: &str,
    descending: bool,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<UserRow>> {
    let column = match sort {
        "username" => "username",
        "email" => "email",
        "role" => "role",
        "created_at" => "created_at",
        "is_active" => "is_active",
        _ => "id",
    };
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(
        "SELECT id, username, email, password_hash, display_name, biography, role, \
         accept_terms_at, terms_version, email_verified_at, is_active, is_shadow_banned, \
         suspended_until, banned_at, ban_reason, banned_by_id, created_at, updated_at, deleted_at \
         FROM users",
    );
    push_directory_filters(&mut builder, filters, chrono::Utc::now().naive_utc());
    builder.push(format!(
        " ORDER BY {column} {} , id {}",
        if descending { "DESC" } else { "ASC" },
        if descending { "DESC" } else { "ASC" },
    ));
    builder.push(" LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<UserRow>().fetch_all(pool).await
}

/// How many accounts match the directory filters.
pub async fn directory_total(pool: &MySqlPool, filters: &DirectoryFilters) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("SELECT COUNT(*) FROM users");
    push_directory_filters(&mut builder, filters, chrono::Utc::now().naive_utc());
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// Clear `suspended_until` for every suspension that has run out; returns the row count.
///
/// The login path already treats an expired suspension as over, so this is housekeeping: without
/// it an admin directory would keep showing `suspended` for an account that can sign in.
pub async fn clear_expired_suspensions(
    pool: &MySqlPool,
    now: chrono::NaiveDateTime,
) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "UPDATE users SET suspended_until = NULL, updated_at = ? \
         WHERE suspended_until IS NOT NULL AND suspended_until <= ?",
    )
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?
    .rows_affected())
}
