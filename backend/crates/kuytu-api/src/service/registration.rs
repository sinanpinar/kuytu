//! Registration and account recovery.
//!
//! Port of `AuthService`'s sign-up, password-reset and address-change paths. Three invariants come
//! straight from the Python service because they are security properties:
//!
//! * **A pending sign-up writes nothing to MySQL.** The row exists only after the mailed code
//!   matches, so an abandoned form cannot occupy an address or a username (ADR-020).
//! * **A wrong code is one answer.** "not correct" and "not correct or has expired" never reveal
//!   whether a challenge existed; the attempt budget is what stops brute force.
//! * **A reset never reveals an account.** Requesting a code for an unknown address answers exactly
//!   like a known one, and issues no code at all.

use chrono::Utc;
use kuytu_core::config::Config;
use kuytu_core::crypto::{create_access_token, hash_password, verify_password};
use kuytu_core::error::ApiError;
use redis::aio::ConnectionManager;
use serde_json::{Map, Value};
use sqlx::MySqlPool;

use crate::dto::auth::RegisterRequest;
use crate::model::user::UserRow;
use crate::repo::user as user_repo;
use crate::service::challenge::{self, CodeOutcome};
use crate::service::email::{self, SmtpSettings};
use crate::service::settings::SettingsService;
use crate::service::{auth as auth_service, validation};

fn invalid_code(missing: bool) -> ApiError {
    let message = if missing {
        "This code is not correct or has expired"
    } else {
        "This code is not correct"
    };
    ApiError::new(http::StatusCode::BAD_REQUEST, "INVALID_CODE", message)
}

fn locked() -> ApiError {
    ApiError::new(
        http::StatusCode::TOO_MANY_REQUESTS,
        "INVALID_CODE",
        "Too many wrong codes. Request a new code and try again.",
    )
    .with_header(
        http::HeaderName::from_static("retry-after"),
        http::HeaderValue::from_static("60"),
    )
}

fn unavailable() -> ApiError {
    ApiError::new(
        http::StatusCode::SERVICE_UNAVAILABLE,
        "VERIFICATION_UNAVAILABLE",
        "Verification codes cannot be issued right now. Please try again later.",
    )
}

fn delivery_failed(detail: &str) -> ApiError {
    let code = if detail.starts_with("smtp-") {
        detail.to_ascii_uppercase().replace('-', "_")
    } else {
        "EMAIL_DELIVERY_FAILED".to_owned()
    };
    ApiError::new(
        http::StatusCode::SERVICE_UNAVAILABLE,
        code,
        "The confirmation e-mail could not be delivered right now.",
    )
}

/// The terms version stored when a client sends none.
///
/// **Must equal `LEGAL_DOCUMENTS.version` in `frontend/src/lib/legal/config.ts`.** A stored
/// acceptance has to name a document that was actually published, so a material change to the
/// legal text bumps both values in one commit (ADR-079).
pub const DEFAULT_TERMS_VERSION: &str = "1.2.0";

/// Whether a code may travel back in the response.
///
/// Both conditions must hold: the deployment opted in with `AUTH_ECHO_CODES` (off by default) and
/// the relay is switched off, i.e. the messages are being logged. Production cannot boot in that
/// state, so this is not a hole (ADR-027).
pub fn codes_in_response(config: &Config, smtp: &SmtpSettings) -> bool {
    config.auth_echo_codes && !smtp.enabled
}

/// The code lifetime in minutes (`EMAIL_VERIFY_CODE_TTL_MINUTES`).
fn code_ttl_minutes(settings: &SettingsService) -> i64 {
    settings.get_int("EMAIL_VERIFY_CODE_TTL_MINUTES").max(1)
}

/// The wrong-code budget (`EMAIL_VERIFY_MAX_ATTEMPTS`).
fn code_max_attempts(settings: &SettingsService) -> i64 {
    settings.get_int("EMAIL_VERIFY_MAX_ATTEMPTS").max(1)
}

/// A 409 naming which identity value is taken: the address first, because signing in needs it.
async fn assert_identity_available(
    pool: &MySqlPool,
    email: &str,
    username: &str,
) -> Result<(), ApiError> {
    if user_repo::email_exists(pool, email)
        .await
        .map_err(ApiError::internal)?
    {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "EMAIL_TAKEN",
            "This email address is already in use",
        ));
    }
    if user_repo::username_exists(pool, username)
        .await
        .map_err(ApiError::internal)?
    {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "USERNAME_TAKEN",
            "This username is already taken",
        ));
    }
    Ok(())
}

/// Verify a code or answer with the matching error.
async fn require_code(
    redis: &mut ConnectionManager,
    key: &str,
    binding: &str,
    code: &str,
    config: &Config,
    settings: &SettingsService,
) -> Result<Map<String, Value>, ApiError> {
    match challenge::verify_code(
        redis,
        key,
        binding,
        code,
        &config.jwt_secret,
        code_max_attempts(settings),
    )
    .await?
    {
        CodeOutcome::Verified(payload) => Ok(*payload),
        CodeOutcome::Locked => Err(locked()),
        CodeOutcome::Invalid => Err(invalid_code(false)),
        CodeOutcome::Missing => Err(invalid_code(true)),
    }
}

/// `POST /auth/register` — validate, store the pending sign-up, mail the code.
///
/// Returns `(registration_id, code)`; the handler decides whether the code may travel back.
pub async fn start_registration(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    config: &Config,
    settings: &SettingsService,
    form: &RegisterRequest,
) -> Result<(String, String), ApiError> {
    validation::validate_username(&form.username)
        .map_err(|message| ApiError::validation(message).with_field("username"))?;
    validation::validate_email(&form.email)
        .map_err(|message| ApiError::validation(message).with_field("email"))?;
    validation::validate_password_strength(&form.password)
        .map_err(|message| ApiError::validation(message).with_field("password"))?;
    if !form.accept_terms {
        return Err(
            ApiError::validation("You must accept the terms of service").with_field("accept_terms")
        );
    }
    let display_name = match form.display_name.as_deref() {
        Some(value) if !value.trim().is_empty() => Some(
            validation::sanitize_line(value)
                .map_err(|message| ApiError::validation(message).with_field("display_name"))?,
        ),
        _ => None,
    };

    assert_identity_available(pool, &form.email, &form.username).await?;

    let password_hash = tokio::task::spawn_blocking({
        let password = form.password.clone();
        move || hash_password(&password)
    })
    .await
    .map_err(ApiError::internal)?
    .map_err(ApiError::internal)?;

    let registration_id = uuid::Uuid::new_v4().simple().to_string();
    let terms_version = form
        .terms_version
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_TERMS_VERSION.to_owned());

    let mut payload: Map<String, Value> = Map::new();
    payload.insert("username".into(), Value::String(form.username.clone()));
    payload.insert("email".into(), Value::String(form.email.to_lowercase()));
    payload.insert("password_hash".into(), Value::String(password_hash));
    payload.insert(
        "accept_terms_at".into(),
        Value::String(
            Utc::now()
                .naive_utc()
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string(),
        ),
    );
    payload.insert("terms_version".into(), Value::String(terms_version));
    payload.insert(
        "display_name".into(),
        display_name.map(Value::String).unwrap_or(Value::Null),
    );

    let key = format!("registration:{registration_id}");
    let written = challenge::write_code(
        redis,
        &key,
        &registration_id,
        &payload,
        &config.jwt_secret,
        code_ttl_minutes(settings) * 60,
    )
    .await?;
    let Some(code) = written else {
        return Err(unavailable());
    };

    let smtp = SmtpSettings::load(pool, config)
        .await
        .map_err(ApiError::internal)?;
    let delivery = email::send_verification_code(
        &smtp,
        &config.site_url,
        &form.email.to_lowercase(),
        &code,
        code_ttl_minutes(settings),
    )
    .await;
    if !delivery.delivered {
        // A dead relay must not leave the address reserved for the code's lifetime.
        challenge::drop_challenge(redis, &key).await?;
        return Err(delivery_failed(&delivery.detail));
    }

    Ok((registration_id, code))
}

/// `POST /auth/register/confirm` — create the account once the code matches, and open a session.
pub async fn confirm_registration(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    config: &Config,
    settings: &SettingsService,
    registration_id: &str,
    code: &str,
) -> Result<(UserRow, String, String), ApiError> {
    let key = format!("registration:{registration_id}");
    let payload = require_code(redis, &key, registration_id, code, config, settings).await?;

    let field = |name: &str| -> String {
        payload
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let username = field("username");
    let email = field("email");
    // The address may have been claimed while the code was in flight; the unique index is the
    // final authority, this check is the friendly answer.
    assert_identity_available(pool, &email, &username).await?;

    let accept_terms_at =
        chrono::NaiveDateTime::parse_from_str(&field("accept_terms_at"), "%Y-%m-%dT%H:%M:%S")
            .map_err(|_| invalid_code(false))?;
    let display_name = payload
        .get("display_name")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let password_hash = field("password_hash");
    let terms_version = field("terms_version");

    let user = user_repo::create(
        pool,
        &user_repo::NewUser {
            username: &username,
            email: &email,
            password_hash: &password_hash,
            accept_terms_at,
            terms_version: &terms_version,
            display_name: display_name.as_deref(),
        },
    )
    .await
    .map_err(ApiError::internal)?;

    let access_token = create_access_token(
        user.id,
        &user.role,
        settings.get_int("ACCESS_TOKEN_EXPIRE_MINUTES"),
        &config.jwt_secret,
    )
    .map_err(ApiError::internal)?;
    let refresh_token = auth_service::create_refresh_token(
        redis,
        user.id,
        &user.role,
        None,
        0,
        settings.refresh_token_seconds(),
    )
    .await?;

    Ok((user, access_token, refresh_token))
}

/// `POST /auth/register/resend-code` — a fresh code and a reset attempt budget.
pub async fn resend_registration_code(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    config: &Config,
    settings: &SettingsService,
    registration_id: &str,
) -> Result<String, ApiError> {
    let key = format!("registration:{registration_id}");
    let Some(mut payload) = challenge::read_challenge(redis, &key).await? else {
        return Err(ApiError::new(
            http::StatusCode::BAD_REQUEST,
            "INVALID_TOKEN",
            "This sign-up has expired. Please start again.",
        ));
    };
    payload.remove("digest");
    payload.remove("attempts");

    let Some(code) = challenge::write_code(
        redis,
        &key,
        registration_id,
        &payload,
        &config.jwt_secret,
        code_ttl_minutes(settings) * 60,
    )
    .await?
    else {
        return Err(unavailable());
    };

    let email_address = payload
        .get("email")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let smtp = SmtpSettings::load(pool, config)
        .await
        .map_err(ApiError::internal)?;
    let delivery = email::send_verification_code(
        &smtp,
        &config.site_url,
        &email_address,
        &code,
        code_ttl_minutes(settings),
    )
    .await;
    if !delivery.delivered {
        challenge::drop_challenge(redis, &key).await?;
        return Err(delivery_failed(&delivery.detail));
    }
    Ok(code)
}

/// `POST /auth/request-password-reset` — mail a code, or answer exactly the same without one.
///
/// An unknown address issues **no** code, so a caller cannot tell the two answers apart; the
/// response shape is identical either way.
pub async fn request_password_reset_code(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    config: &Config,
    settings: &SettingsService,
    email_address: &str,
) -> Result<Option<String>, ApiError> {
    let Some(user) = user_repo::get_by_email(pool, email_address)
        .await
        .map_err(ApiError::internal)?
    else {
        return Ok(None);
    };

    let binding = user.id.to_string();
    let mut payload: Map<String, Value> = Map::new();
    payload.insert("user_id".into(), Value::from(user.id));

    let Some(code) = challenge::write_code(
        redis,
        &format!("password_reset:{binding}"),
        &binding,
        &payload,
        &config.jwt_secret,
        code_ttl_minutes(settings) * 60,
    )
    .await?
    else {
        return Err(unavailable());
    };

    let smtp = SmtpSettings::load(pool, config)
        .await
        .map_err(ApiError::internal)?;
    let delivery = email::send_password_reset_code(
        &smtp,
        &config.site_url,
        &user.email,
        &code,
        code_ttl_minutes(settings),
    )
    .await;
    if !delivery.delivered {
        challenge::drop_challenge(redis, &format!("password_reset:{binding}")).await?;
        return Err(delivery_failed(&delivery.detail));
    }
    Ok(Some(code))
}

/// `POST /auth/reset-password` — set the new password and close every session.
pub async fn reset_password_with_code(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    config: &Config,
    settings: &SettingsService,
    email_address: &str,
    code: &str,
    new_password: &str,
) -> Result<(), ApiError> {
    validation::validate_password_strength(new_password)
        .map_err(|message| ApiError::validation(message).with_field("new_password"))?;

    let Some(user) = user_repo::get_by_email(pool, email_address)
        .await
        .map_err(ApiError::internal)?
    else {
        return Err(invalid_code(true));
    };
    let binding = user.id.to_string();
    require_code(
        redis,
        &format!("password_reset:{binding}"),
        &binding,
        code,
        config,
        settings,
    )
    .await?;

    let hash = tokio::task::spawn_blocking({
        let password = new_password.to_owned();
        move || hash_password(&password)
    })
    .await
    .map_err(ApiError::internal)?
    .map_err(ApiError::internal)?;

    user_repo::update_password(pool, user.id, &hash)
        .await
        .map_err(ApiError::internal)?;
    // A reset means the old credentials are suspect: every session ends.
    auth_service::logout_all(redis, user.id).await?;
    Ok(())
}

/// `POST /auth/change-password` — verify the current password, rotate the session.
pub async fn change_password(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    config: &Config,
    settings: &SettingsService,
    user_id: i64,
    current_password: &str,
    new_password: &str,
) -> Result<(UserRow, String, String), ApiError> {
    let Some(user) = user_repo::get_by_id(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|user| user.deleted_at.is_none())
    else {
        return Err(ApiError::unauthorized("Invalid or expired token"));
    };

    let matches = tokio::task::spawn_blocking({
        let password = current_password.to_owned();
        let hash = user.password_hash.clone();
        move || verify_password(&password, &hash)
    })
    .await
    .map_err(ApiError::internal)?;
    if !matches {
        return Err(ApiError::new(
            http::StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "Current password is not correct",
        ));
    }

    validation::validate_password_strength(new_password)
        .map_err(|message| ApiError::validation(message).with_field("new_password"))?;
    if verify_same(new_password, &user.password_hash).await? {
        return Err(ApiError::new(
            http::StatusCode::UNPROCESSABLE_ENTITY,
            "PASSWORD_UNCHANGED",
            "Choose a password different from the current one",
        ));
    }

    let hash = tokio::task::spawn_blocking({
        let password = new_password.to_owned();
        move || hash_password(&password)
    })
    .await
    .map_err(ApiError::internal)?
    .map_err(ApiError::internal)?;
    user_repo::update_password(pool, user.id, &hash)
        .await
        .map_err(ApiError::internal)?;

    // Every other device is signed out, then this one gets a fresh pair.
    auth_service::logout_all(redis, user.id).await?;
    let access_token = create_access_token(
        user.id,
        &user.role,
        settings.get_int("ACCESS_TOKEN_EXPIRE_MINUTES"),
        &config.jwt_secret,
    )
    .map_err(ApiError::internal)?;
    let refresh_token = auth_service::create_refresh_token(
        redis,
        user.id,
        &user.role,
        None,
        0,
        settings.refresh_token_seconds(),
    )
    .await?;
    Ok((user, access_token, refresh_token))
}

/// Does the candidate equal the stored password? Used to refuse a no-op change.
async fn verify_same(candidate: &str, hash: &str) -> Result<bool, ApiError> {
    let candidate = candidate.to_owned();
    let hash = hash.to_owned();
    tokio::task::spawn_blocking(move || verify_password(&candidate, &hash))
        .await
        .map_err(ApiError::internal)
}

/// `POST /auth/change-email` — mail a code to the *new* address; the column does not move yet.
pub async fn start_email_change(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    config: &Config,
    settings: &SettingsService,
    user_id: i64,
    new_email: &str,
    current_password: &str,
) -> Result<String, ApiError> {
    validation::validate_email(new_email)
        .map_err(|message| ApiError::validation(message).with_field("new_email"))?;

    let Some(user) = user_repo::get_by_id(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|user| user.deleted_at.is_none())
    else {
        return Err(ApiError::unauthorized("Invalid or expired token"));
    };

    // The address is the recovery channel: knowing the password is the point of this step.
    let matches = tokio::task::spawn_blocking({
        let password = current_password.to_owned();
        let hash = user.password_hash.clone();
        move || verify_password(&password, &hash)
    })
    .await
    .map_err(ApiError::internal)?;
    if !matches {
        return Err(ApiError::new(
            http::StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "Current password is not correct",
        ));
    }

    let lowered = new_email.to_lowercase();
    if lowered == user.email {
        return Err(ApiError::new(
            http::StatusCode::UNPROCESSABLE_ENTITY,
            "EMAIL_UNCHANGED",
            "This is already your email address",
        ));
    }
    if user_repo::email_exists(pool, &lowered)
        .await
        .map_err(ApiError::internal)?
    {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "EMAIL_TAKEN",
            "This email address is already in use",
        ));
    }

    let binding = user.id.to_string();
    let key = format!("email_change:{binding}");
    let mut payload: Map<String, Value> = Map::new();
    payload.insert("user_id".into(), Value::from(user.id));
    payload.insert("new_email".into(), Value::String(lowered.clone()));

    let Some(code) = challenge::write_code(
        redis,
        &key,
        &binding,
        &payload,
        &config.jwt_secret,
        code_ttl_minutes(settings) * 60,
    )
    .await?
    else {
        return Err(unavailable());
    };

    let smtp = SmtpSettings::load(pool, config)
        .await
        .map_err(ApiError::internal)?;
    let delivery = email::send_email_change_code(
        &smtp,
        &config.site_url,
        &lowered,
        &code,
        code_ttl_minutes(settings),
    )
    .await;
    if !delivery.delivered {
        challenge::drop_challenge(redis, &key).await?;
        return Err(delivery_failed(&delivery.detail));
    }
    Ok(code)
}

/// `POST /auth/change-email/confirm` — apply the pending address; it counts as verified.
pub async fn confirm_email_change(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    config: &Config,
    settings: &SettingsService,
    user_id: i64,
    code: &str,
) -> Result<UserRow, ApiError> {
    let binding = user_id.to_string();
    let payload = require_code(
        redis,
        &format!("email_change:{binding}"),
        &binding,
        code,
        config,
        settings,
    )
    .await?;

    let new_email = payload
        .get("new_email")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    // The address may have been claimed while the code was in flight.
    if user_repo::email_exists(pool, &new_email)
        .await
        .map_err(ApiError::internal)?
    {
        return Err(ApiError::new(
            http::StatusCode::CONFLICT,
            "EMAIL_TAKEN",
            "This email address is already in use",
        ));
    }

    user_repo::update_email(pool, user_id, &new_email)
        .await
        .map_err(ApiError::internal)?;
    user_repo::get_by_id(pool, user_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::unauthorized("Invalid or expired token"))
}
