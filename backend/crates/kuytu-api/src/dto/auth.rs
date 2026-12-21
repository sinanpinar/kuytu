//! Authentication wire shapes.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::dto::user::UserPublicDto;

/// `POST /auth/login`.
///
/// `identifier` is an e-mail address or a username. The legacy `email` key stays accepted as an
/// input alias, because older clients post it (mirrors `AliasChoices("identifier", "email")`).
#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    #[serde(alias = "email")]
    pub identifier: String,
    pub password: String,
}

/// `POST /auth/refresh` and `POST /auth/logout` share one body.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

/// A full session: what `/auth/login` answers.
#[derive(Debug, Serialize, ToSchema)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub refresh_expires_in: i64,
    pub user: UserPublicDto,
}

/// A rotated session: `/auth/refresh` answers the pair **without** the profile.
#[derive(Debug, Serialize, ToSchema)]
pub struct RefreshResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub refresh_expires_in: i64,
}

/// The `{"message": …}` body the logout endpoints answer.
#[derive(Debug, Serialize, ToSchema)]
pub struct MessageResponse {
    pub message: String,
}

impl MessageResponse {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// `POST /auth/register` — the sign-up form.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterRequest {
    pub username: String,
    pub email: String,
    pub password: String,
    pub display_name: Option<String>,
    pub accept_terms: bool,
    #[serde(default)]
    pub terms_version: Option<String>,
}

/// `202` answer to a registration start: no row exists yet, the code proves the address.
#[derive(Debug, Serialize, ToSchema)]
pub struct RegistrationCreated {
    pub registration_id: String,
    pub email: String,
    pub expires_in_minutes: i64,
    pub attempts_left: i64,
    /// Filled only outside production, and only while the relay is off (ADR-023).
    pub verification_code: Option<String>,
}

/// Finish a sign-up with the mailed code.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegistrationConfirm {
    pub registration_id: String,
    pub code: String,
}

/// Ask for a fresh code for a pending sign-up.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegistrationResend {
    pub registration_id: String,
}

/// What a client needs to render a code screen.
#[derive(Debug, Serialize, ToSchema)]
pub struct CodeChallengeResponse {
    pub sent: bool,
    pub expires_in_minutes: i64,
    pub attempts_left: i64,
    pub verification_code: Option<String>,
}

/// Request a password-reset code.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PasswordResetRequest {
    pub email: String,
}

/// Finish a reset with the code from the message.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PasswordResetConfirm {
    pub email: String,
    pub code: String,
    pub new_password: String,
}

/// Change the password of the signed-in account.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PasswordChangeRequest {
    pub current_password: String,
    pub new_password: String,
}

/// Ask for a code at the *new* address.
#[derive(Debug, Deserialize, ToSchema)]
pub struct EmailChangeRequest {
    pub new_email: String,
    pub current_password: String,
}

/// Apply the pending address with the code mailed to it.
#[derive(Debug, Deserialize, ToSchema)]
pub struct EmailChangeConfirm {
    pub code: String,
}
