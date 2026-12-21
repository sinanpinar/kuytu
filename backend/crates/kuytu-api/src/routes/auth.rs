//! `/api/v1/auth/*` — the W1 session endpoints.
//!
//! Registration, e-mail verification and password reset are **not** here yet: they need the SMTP
//! integration and belong to wave W2. The token paths below are complete, including rotation,
//! replay grace and reuse revocation.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use kuytu_core::AppState;
use kuytu_core::error::ApiError;

use crate::dto::auth::{
    CodeChallengeResponse, EmailChangeConfirm, EmailChangeRequest, LoginRequest, MessageResponse,
    PasswordChangeRequest, PasswordResetConfirm, PasswordResetRequest, RefreshRequest,
    RefreshResponse, RegisterRequest, RegistrationConfirm, RegistrationCreated, RegistrationResend,
    TokenResponse,
};
use crate::dto::common::ErrorEnvelope;
use crate::dto::user::{UserPublicDto, UserResponseDto};
use crate::extract::current_user::CurrentUser;
use crate::extract::settings::Settings;
use crate::routes::{App, Body};
use crate::service::email::SmtpSettings;
use crate::service::{auth as auth_service, registration as registration_service};

/// `POST /api/v1/auth/login` — the response order is part of the contract.
#[utoipa::path(
    post,
    path = "/api/v1/auth/login",
    tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Session opened", body = TokenResponse),
        (status = 401, description = "Invalid credentials", body = ErrorEnvelope),
        (status = 422, description = "Malformed request body", body = ErrorEnvelope),
        (status = 429, description = "Too many attempts", body = ErrorEnvelope),
    )
)]
pub async fn login(
    State(state): App,
    Settings(settings): Settings,
    Body(body): Body<LoginRequest>,
) -> Result<Json<TokenResponse>, ApiError> {
    let mut redis = state.redis.clone();
    let (user, access_token, refresh_token) = auth_service::login(
        &state.db,
        &mut redis,
        &settings,
        &state.config,
        &body.identifier,
        &body.password,
    )
    .await?;

    Ok(Json(TokenResponse {
        access_token,
        refresh_token,
        token_type: "bearer",
        expires_in: settings.access_token_seconds(),
        refresh_expires_in: settings.refresh_token_seconds(),
        user: UserPublicDto::from_row(&user),
    }))
}

/// `POST /api/v1/auth/refresh` — rotates both tokens and answers the pair without the profile.
#[utoipa::path(
    post,
    path = "/api/v1/auth/refresh",
    tag = "auth",
    request_body = RefreshRequest,
    responses(
        (status = 200, description = "Rotated pair", body = RefreshResponse),
        (status = 401, description = "Unknown, expired or reused token", body = ErrorEnvelope),
        (status = 422, description = "Malformed request body", body = ErrorEnvelope),
    )
)]
pub async fn refresh(
    State(state): App,
    Settings(settings): Settings,
    Body(body): Body<RefreshRequest>,
) -> Result<Json<RefreshResponse>, ApiError> {
    let mut redis = state.redis.clone();
    let (access_token, refresh_token) = auth_service::refresh(
        &state.db,
        &mut redis,
        &settings,
        &state.config,
        &body.refresh_token,
    )
    .await?;

    Ok(Json(RefreshResponse {
        access_token,
        refresh_token,
        token_type: "bearer",
        expires_in: settings.access_token_seconds(),
        refresh_expires_in: settings.refresh_token_seconds(),
    }))
}

/// `POST /api/v1/auth/logout` — revokes one refresh token and its grace entry.
#[utoipa::path(
    post,
    path = "/api/v1/auth/logout",
    tag = "auth",
    request_body = RefreshRequest,
    responses(
        (status = 200, description = "Session revoked", body = MessageResponse),
        (status = 422, description = "Malformed request body", body = ErrorEnvelope),
    )
)]
pub async fn logout(
    State(state): App,
    Body(body): Body<RefreshRequest>,
) -> Result<Json<MessageResponse>, ApiError> {
    let mut redis = state.redis.clone();
    auth_service::logout(&mut redis, &body.refresh_token).await?;
    Ok(Json(MessageResponse::new("Successfully logged out")))
}

/// `POST /api/v1/auth/logout-all` — closes every session of the authenticated account.
#[utoipa::path(
    post,
    path = "/api/v1/auth/logout-all",
    tag = "auth",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Every session closed", body = MessageResponse),
        (status = 401, description = "Missing or invalid access token", body = ErrorEnvelope),
    )
)]
pub async fn logout_all(
    State(state): App,
    crate::extract::current_user::CurrentUser(user_id): crate::extract::current_user::CurrentUser,
) -> Result<Json<MessageResponse>, ApiError> {
    let mut redis = state.redis.clone();
    auth_service::logout_all(&mut redis, user_id).await?;
    Ok(Json(MessageResponse::new("All sessions closed")))
}

/// `POST /api/v1/auth/register` — start a sign-up; nothing is written to MySQL yet.
#[utoipa::path(
    post,
    path = "/api/v1/auth/register",
    tag = "auth",
    request_body = RegisterRequest,
    responses(
        (status = 202, description = "Code mailed, sign-up pending", body = RegistrationCreated),
        (status = 409, description = "The address or username is taken", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
        (status = 503, description = "Codes cannot be issued or delivered", body = ErrorEnvelope),
    )
)]
pub async fn register(
    State(state): State<AppState>,
    Settings(settings): Settings,
    Body(body): Body<RegisterRequest>,
) -> Result<(StatusCode, Json<RegistrationCreated>), ApiError> {
    let mut redis = state.redis.clone();
    let (registration_id, code) = registration_service::start_registration(
        &state.db,
        &mut redis,
        &state.config,
        &settings,
        &body,
    )
    .await?;

    let smtp = SmtpSettings::load(&state.db, &state.config)
        .await
        .map_err(ApiError::internal)?;
    let echo = registration_service::codes_in_response(&state.config, &smtp);

    Ok((
        StatusCode::ACCEPTED,
        Json(RegistrationCreated {
            registration_id,
            email: body.email.to_lowercase(),
            expires_in_minutes: settings.get_int("EMAIL_VERIFY_CODE_TTL_MINUTES").max(1),
            attempts_left: settings.get_int("EMAIL_VERIFY_MAX_ATTEMPTS").max(1),
            verification_code: if echo { Some(code) } else { None },
        }),
    ))
}

/// `POST /api/v1/auth/register/confirm` — finish a sign-up and open a session.
#[utoipa::path(
    post,
    path = "/api/v1/auth/register/confirm",
    tag = "auth",
    request_body = RegistrationConfirm,
    responses(
        (status = 201, description = "Account created, session opened", body = TokenResponse),
        (status = 400, description = "Wrong or expired code", body = ErrorEnvelope),
        (status = 409, description = "The identity was claimed meanwhile", body = ErrorEnvelope),
        (status = 422, description = "Malformed request body", body = ErrorEnvelope),
        (status = 429, description = "The attempt budget is spent", body = ErrorEnvelope),
    )
)]
pub async fn confirm_registration(
    State(state): State<AppState>,
    Settings(settings): Settings,
    Body(body): Body<RegistrationConfirm>,
) -> Result<(StatusCode, Json<TokenResponse>), ApiError> {
    let mut redis = state.redis.clone();
    let (user, access_token, refresh_token) = registration_service::confirm_registration(
        &state.db,
        &mut redis,
        &state.config,
        &settings,
        &body.registration_id,
        &body.code,
    )
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(TokenResponse {
            access_token,
            refresh_token,
            token_type: "bearer",
            expires_in: settings.access_token_seconds(),
            refresh_expires_in: settings.refresh_token_seconds(),
            user: UserPublicDto::from_row(&user),
        }),
    ))
}

/// `POST /api/v1/auth/register/resend-code` — a fresh code for a pending sign-up.
#[utoipa::path(
    post,
    path = "/api/v1/auth/register/resend-code",
    tag = "auth",
    request_body = RegistrationResend,
    responses(
        (status = 200, description = "A new code was mailed", body = CodeChallengeResponse),
        (status = 400, description = "The sign-up has expired", body = ErrorEnvelope),
        (status = 422, description = "Malformed request body", body = ErrorEnvelope),
        (status = 503, description = "Codes cannot be issued or delivered", body = ErrorEnvelope),
    )
)]
pub async fn resend_registration_code(
    State(state): State<AppState>,
    Settings(settings): Settings,
    Body(body): Body<RegistrationResend>,
) -> Result<Json<CodeChallengeResponse>, ApiError> {
    let mut redis = state.redis.clone();
    let code = registration_service::resend_registration_code(
        &state.db,
        &mut redis,
        &state.config,
        &settings,
        &body.registration_id,
    )
    .await?;

    let smtp = SmtpSettings::load(&state.db, &state.config)
        .await
        .map_err(ApiError::internal)?;
    let echo = registration_service::codes_in_response(&state.config, &smtp);

    Ok(Json(CodeChallengeResponse {
        sent: true,
        expires_in_minutes: settings.get_int("EMAIL_VERIFY_CODE_TTL_MINUTES").max(1),
        attempts_left: settings.get_int("EMAIL_VERIFY_MAX_ATTEMPTS").max(1),
        verification_code: if echo { Some(code) } else { None },
    }))
}

/// `POST /api/v1/auth/request-password-reset` — a code, or the same answer without one.
#[utoipa::path(
    post,
    path = "/api/v1/auth/request-password-reset",
    tag = "auth",
    request_body = PasswordResetRequest,
    responses(
        (status = 200, description = "Identical whether or not the address exists", body = CodeChallengeResponse),
        (status = 422, description = "The address is malformed", body = ErrorEnvelope),
        (status = 503, description = "Codes cannot be issued or delivered", body = ErrorEnvelope),
    )
)]
pub async fn request_password_reset(
    State(state): State<AppState>,
    Settings(settings): Settings,
    Body(body): Body<PasswordResetRequest>,
) -> Result<Json<CodeChallengeResponse>, ApiError> {
    let mut redis = state.redis.clone();
    let code = registration_service::request_password_reset_code(
        &state.db,
        &mut redis,
        &state.config,
        &settings,
        &body.email,
    )
    .await?;

    let smtp = SmtpSettings::load(&state.db, &state.config)
        .await
        .map_err(ApiError::internal)?;
    // An unknown address yields no code at all, so the two answers stay indistinguishable.
    let echo = registration_service::codes_in_response(&state.config, &smtp);

    Ok(Json(CodeChallengeResponse {
        sent: true,
        expires_in_minutes: settings.get_int("EMAIL_VERIFY_CODE_TTL_MINUTES").max(1),
        attempts_left: settings.get_int("EMAIL_VERIFY_MAX_ATTEMPTS").max(1),
        verification_code: if echo { code } else { None },
    }))
}

/// `POST /api/v1/auth/reset-password` — set the password and close every session.
#[utoipa::path(
    post,
    path = "/api/v1/auth/reset-password",
    tag = "auth",
    request_body = PasswordResetConfirm,
    responses(
        (status = 200, description = "Password replaced", body = MessageResponse),
        (status = 400, description = "Wrong or expired code", body = ErrorEnvelope),
        (status = 422, description = "The new password is too weak", body = ErrorEnvelope),
        (status = 429, description = "The attempt budget is spent", body = ErrorEnvelope),
    )
)]
pub async fn reset_password(
    State(state): State<AppState>,
    Settings(settings): Settings,
    Body(body): Body<PasswordResetConfirm>,
) -> Result<Json<MessageResponse>, ApiError> {
    let mut redis = state.redis.clone();
    registration_service::reset_password_with_code(
        &state.db,
        &mut redis,
        &state.config,
        &settings,
        &body.email,
        &body.code,
        &body.new_password,
    )
    .await?;
    Ok(Json(MessageResponse::new(
        "Your password has been successfully reset",
    )))
}

/// `POST /api/v1/auth/change-password` — verify the current one and rotate the session.
#[utoipa::path(
    post,
    path = "/api/v1/auth/change-password",
    tag = "auth",
    security(("bearer" = [])),
    request_body = PasswordChangeRequest,
    responses(
        (status = 200, description = "Password changed, fresh session", body = TokenResponse),
        (status = 401, description = "No session, or the current password is wrong", body = ErrorEnvelope),
        (status = 422, description = "The new password is too weak or unchanged", body = ErrorEnvelope),
    )
)]
pub async fn change_password(
    State(state): State<AppState>,
    CurrentUser(user_id): CurrentUser,
    Settings(settings): Settings,
    Body(body): Body<PasswordChangeRequest>,
) -> Result<Json<TokenResponse>, ApiError> {
    let mut redis = state.redis.clone();
    let (user, access_token, refresh_token) = registration_service::change_password(
        &state.db,
        &mut redis,
        &state.config,
        &settings,
        user_id,
        &body.current_password,
        &body.new_password,
    )
    .await?;

    Ok(Json(TokenResponse {
        access_token,
        refresh_token,
        token_type: "bearer",
        expires_in: settings.access_token_seconds(),
        refresh_expires_in: settings.refresh_token_seconds(),
        user: UserPublicDto::from_row(&user),
    }))
}

/// `POST /api/v1/auth/change-email` — a code goes to the new address.
#[utoipa::path(
    post,
    path = "/api/v1/auth/change-email",
    tag = "auth",
    security(("bearer" = [])),
    request_body = EmailChangeRequest,
    responses(
        (status = 202, description = "Code mailed to the new address", body = CodeChallengeResponse),
        (status = 401, description = "No session, or the password is wrong", body = ErrorEnvelope),
        (status = 409, description = "The address belongs to another account", body = ErrorEnvelope),
        (status = 422, description = "The address is malformed or unchanged", body = ErrorEnvelope),
    )
)]
pub async fn request_email_change(
    State(state): State<AppState>,
    CurrentUser(user_id): CurrentUser,
    Settings(settings): Settings,
    Body(body): Body<EmailChangeRequest>,
) -> Result<(StatusCode, Json<CodeChallengeResponse>), ApiError> {
    let mut redis = state.redis.clone();
    let code = registration_service::start_email_change(
        &state.db,
        &mut redis,
        &state.config,
        &settings,
        user_id,
        &body.new_email,
        &body.current_password,
    )
    .await?;

    let smtp = SmtpSettings::load(&state.db, &state.config)
        .await
        .map_err(ApiError::internal)?;
    let echo = registration_service::codes_in_response(&state.config, &smtp);

    Ok((
        StatusCode::ACCEPTED,
        Json(CodeChallengeResponse {
            sent: true,
            expires_in_minutes: settings.get_int("EMAIL_VERIFY_CODE_TTL_MINUTES").max(1),
            attempts_left: settings.get_int("EMAIL_VERIFY_MAX_ATTEMPTS").max(1),
            verification_code: if echo { Some(code) } else { None },
        }),
    ))
}

/// `POST /api/v1/auth/change-email/confirm` — apply the pending address.
#[utoipa::path(
    post,
    path = "/api/v1/auth/change-email/confirm",
    tag = "auth",
    security(("bearer" = [])),
    request_body = EmailChangeConfirm,
    responses(
        (status = 200, description = "The address moved and counts as verified", body = UserResponseDto),
        (status = 400, description = "Wrong or expired code", body = ErrorEnvelope),
        (status = 409, description = "The address was claimed meanwhile", body = ErrorEnvelope),
        (status = 422, description = "Malformed request body", body = ErrorEnvelope),
    )
)]
pub async fn confirm_email_change(
    State(state): State<AppState>,
    CurrentUser(user_id): CurrentUser,
    Settings(settings): Settings,
    Body(body): Body<EmailChangeConfirm>,
) -> Result<Json<UserResponseDto>, ApiError> {
    let mut redis = state.redis.clone();
    let user = registration_service::confirm_email_change(
        &state.db,
        &mut redis,
        &state.config,
        &settings,
        user_id,
        &body.code,
    )
    .await?;
    Ok(Json(UserResponseDto::from_row(&user)))
}
