//! `/api/v1/users/*` — the W1 profile read.

use axum::Json;
use axum::extract::{Query, State};
use kuytu_core::error::ApiError;

use crate::dto::common::ErrorEnvelope;
use crate::dto::user::UserResponseDto;
use crate::extract::current_user::CurrentUser;
use crate::extract::settings::Settings;
use crate::extract::verified::VerifiedUser;
use crate::routes::{App, Body, IdParam};
use crate::service::pagination::{Pagination, RawPagination};
use crate::service::user as user_service;

/// `GET /api/v1/users/me` — the signed-in account's own profile.
#[utoipa::path(
    get,
    path = "/api/v1/users/me",
    tag = "users",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The account's own profile", body = UserResponseDto),
        (status = 401, description = "Missing, invalid or expired token", body = ErrorEnvelope),
    )
)]
pub async fn me(
    State(state): App,
    CurrentUser(user_id): CurrentUser,
) -> Result<Json<UserResponseDto>, ApiError> {
    Ok(Json(user_service::own_profile(&state.db, user_id).await?))
}

/// `GET /api/v1/users/me/stories` — every story of the signed-in author, drafts included.
#[utoipa::path(
    get,
    path = "/api/v1/users/me/stories",
    tag = "users",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (bounded by the configured maximum)"),
    ),
    responses(
        (status = 200, description = "The author's stories", body = Vec<crate::dto::story::StoryListDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 422, description = "A pagination bound was violated", body = ErrorEnvelope),
    )
)]
pub async fn my_stories(
    State(state): App,
    CurrentUser(user_id): CurrentUser,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<Json<Vec<crate::dto::story::StoryListDto>>, ApiError> {
    let page = Pagination::from_query(&raw, &settings, Some(50))?;
    Ok(Json(
        crate::service::story::list_own(&state.db, user_id, page.skip, page.limit).await?,
    ))
}

/// The author shelf's query: pagination plus the shared order whitelist (ADR-137).
#[derive(Debug, Default, serde::Deserialize)]
pub struct AuthorShelfQuery {
    pub skip: Option<String>,
    pub limit: Option<String>,
    pub sort: Option<String>,
}

/// `GET /api/v1/users/{user_id}/stories` — an author's published shelf.
#[utoipa::path(
    get,
    path = "/api/v1/users/{user_id}/stories",
    tag = "users",
    params(
        ("user_id" = i64, Path, description = "Author id"),
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (bounded by the configured maximum)"),
        ("sort" = Option<String>, Query, description = "newest (default), oldest, popular (longest), most_read or most_liked"),
    ),
    responses(
        (status = 200, description = "Published stories of the author", body = Vec<crate::dto::story::StoryListDto>),
        (status = 422, description = "A bound or an id was invalid", body = ErrorEnvelope),
    )
)]
pub async fn author_stories(
    State(state): App,
    IdParam(user_id): IdParam,
    Query(query): Query<AuthorShelfQuery>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let raw = RawPagination {
        skip: query.skip,
        limit: query.limit,
    };
    let page = Pagination::from_query(&raw, &settings, Some(20))?;
    let sort = query.sort.unwrap_or_else(|| "newest".to_owned());
    let (items, total) =
        crate::service::story::list_by_author(&state.db, user_id, &sort, page.skip, page.limit)
            .await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `GET /api/v1/users/{user_id}` — a public profile.
#[utoipa::path(
    get,
    path = "/api/v1/users/{user_id}",
    tag = "users",
    params(("user_id" = i64, Path, description = "Account id")),
    responses(
        (status = 200, description = "The public profile", body = crate::dto::user::UserPublicDto),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn public_profile(
    State(state): App,
    IdParam(user_id): IdParam,
) -> Result<Json<crate::dto::user::UserPublicDto>, ApiError> {
    Ok(Json(
        crate::service::user::public_profile(&state.db, user_id).await?,
    ))
}

/// The profile edit body.
#[derive(Debug, Default, serde::Deserialize, utoipa::ToSchema)]
pub struct UserUpdate {
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub biography: Option<String>,
}

/// `PATCH /api/v1/users/me` — edit the caller's own profile.
///
/// A verified address is required while `EMAIL_VERIFICATION_REQUIRED` is on: that is the write gate
/// every other authoring endpoint uses, and a profile edit is a write.
#[utoipa::path(
    patch,
    path = "/api/v1/users/me",
    tag = "users",
    security(("bearer" = [])),
    request_body = UserUpdate,
    responses(
        (status = 200, description = "The updated profile", body = UserResponseDto),
        (status = 422, description = "Invalid input", body = ErrorEnvelope),
    )
)]
pub async fn update_me(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<UserUpdate>,
) -> Result<Json<UserResponseDto>, ApiError> {
    let display_name = match body.display_name.as_deref() {
        Some(value) => Some(Some(
            crate::service::validation::sanitize_line(value)
                .map_err(|message| ApiError::validation(message).with_field("display_name"))?,
        )),
        None => None,
    };
    if let Some(Some(value)) = &display_name
        && value.chars().count() > 100
    {
        return Err(
            ApiError::validation("String should have at most 100 characters")
                .with_field("display_name"),
        );
    }
    let biography = match body.biography.as_deref() {
        Some(value) => Some(Some(
            crate::service::validation::sanitize_multiline(value)
                .map_err(|message| ApiError::validation(message).with_field("biography"))?,
        )),
        None => None,
    };
    crate::repo::user::update_profile(
        &state.db,
        user_id,
        display_name.as_ref().map(|value| value.as_deref()),
        biography.as_ref().map(|value| value.as_deref()),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(user_service::own_profile(&state.db, user_id).await?))
}

/// `GET /api/v1/users/me/export` — everything the caller owns, as one JSON document.
#[utoipa::path(
    get,
    path = "/api/v1/users/me/export",
    tag = "users",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The export document"),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
    )
)]
pub async fn export_my_data(
    State(state): App,
    CurrentUser(user_id): CurrentUser,
) -> Result<axum::response::Response, ApiError> {
    use axum::response::IntoResponse;

    let document = crate::service::account::export(&state.db, user_id).await?;
    let filename = format!(
        "kuytu-account-{user_id}-{}.json",
        chrono::Utc::now().format("%Y%m%d")
    );
    let mut response = Json(document).into_response();
    let headers = response.headers_mut();
    if let Ok(value) = http::HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
    {
        headers.insert(http::header::CONTENT_DISPOSITION, value);
    }
    // The payload is personal data: never cache it.
    headers.insert(
        http::header::CACHE_CONTROL,
        http::HeaderValue::from_static("no-store"),
    );
    Ok(response)
}

/// The deletion body.
#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
pub struct AccountDeletionRequest {
    pub password: String,
    pub confirm: String,
}

/// `DELETE /api/v1/users/me` — close the account and start the grace window.
#[utoipa::path(
    delete,
    path = "/api/v1/users/me",
    tag = "users",
    security(("bearer" = [])),
    request_body = AccountDeletionRequest,
    responses(
        (status = 202, description = "The deletion was accepted"),
        (status = 401, description = "Wrong password", body = ErrorEnvelope),
        (status = 422, description = "The confirmation word is missing", body = ErrorEnvelope),
    )
)]
pub async fn delete_my_account(
    State(state): App,
    Settings(settings): Settings,
    CurrentUser(user_id): CurrentUser,
    Body(body): Body<AccountDeletionRequest>,
) -> Result<(http::StatusCode, Json<serde_json::Value>), ApiError> {
    let story_ids = crate::repo::story::ids_by_author(&state.db, user_id)
        .await
        .map_err(ApiError::internal)?;
    let (grace_ends_at, balance) = crate::service::account::request_deletion(
        &state.db,
        &settings,
        user_id,
        &body.password,
        &body.confirm,
    )
    .await?;
    for story_id in story_ids {
        crate::routes::invalidate_story(&state, story_id).await;
    }
    // Every refresh token goes; without one the account cannot be resumed by a stale session.
    let mut redis = state.redis.clone();
    crate::service::auth::logout_all(&mut redis, user_id).await?;
    Ok((
        http::StatusCode::ACCEPTED,
        Json(serde_json::json!({
            "deleted": true,
            "grace_ends_at": grace_ends_at,
            "coin_balance": balance,
        })),
    ))
}
