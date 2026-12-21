//! HTTP routes, one module per domain (matching `app/api/v1/routers/`).

pub mod admin_integrations;
pub mod admin_moderation;
pub mod admin_settings;
pub mod admin_taxonomy;
pub mod ads;
pub mod ai_stories;
pub mod analytics;
pub mod auth;
pub mod automation;
pub mod chapters;
pub mod health;
pub mod moderation;
pub mod order;
pub mod search;
pub mod social;
pub mod stories;
pub mod taxonomy;
pub mod users;
pub mod wallet;

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{FromRequest, FromRequestParts, Path, Request};
use http::StatusCode;
use http::request::Parts;
use kuytu_core::error::ApiError;

/// State alias so handlers read `State<AppState>` without a long path.
pub type App = axum::extract::State<kuytu_core::AppState>;

/// Turn a JSON body rejection into the project's validation envelope.
///
/// Pydantic answers 422 with the offending message; axum would answer its own plain-text 400/415.
/// The sentence is forwarded as-is (it names the missing field) so the frontend's error mapping
/// keeps working.
pub fn body_error(rejection: JsonRejection) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
        rejection.body_text(),
    )
}

/// Turn a path-parameter rejection into the same envelope, naming the parameter.
pub fn path_error(_rejection: PathRejection, field: &str) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
        "Input should be a valid integer, unable to parse string as an integer",
    )
    .with_field(field)
}

/// A JSON body extractor whose failures are [`ApiError`] (not axum's plain-text rejection).
pub struct Body<T>(pub T);

impl<S, T> FromRequest<S> for Body<T>
where
    S: Send + Sync,
    T: serde::de::DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Json(value) = Json::<T>::from_request(request, state)
            .await
            .map_err(body_error)?;
        Ok(Self(value))
    }
}

/// A path parameter whose failures are [`ApiError`], with the field name it belongs to.
pub struct IdParam(pub i64);

impl<S> FromRequestParts<S> for IdParam
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path(value) = Path::<i64>::from_request_parts(parts, state)
            .await
            .map_err(|rejection| path_error(rejection, "id"))?;
        Ok(Self(value))
    }
}

/// A list response whose count travels in `X-Total-Count` (ADR-114).
///
/// The frozen contract describes these bodies as a plain array, so the total cannot move into the
/// payload without breaking every existing client (`openapi.golden.json` documents no response
/// header, which is why adding one is not a contract change). Four routers already hand-rolled this
/// pair of lines; a fifth copy would be the one that forgets to set it on a cache hit.
///
/// A header that cannot be built is silently skipped — the body is still correct, and the only way
/// `from_str` fails is a number no counter produces.
pub fn with_total_count<T: serde::Serialize>(items: T, total: i64) -> axum::response::Response {
    use axum::response::IntoResponse;

    let mut response = axum::Json(items).into_response();
    if let Ok(value) = http::HeaderValue::from_str(&total.to_string()) {
        response.headers_mut().insert(
            http::header::HeaderName::from_static("x-total-count"),
            value,
        );
    }
    response
}

/// Drop the cache entry of one story and every cached listing page.
///
/// Called after any write that can change a public page. A cache that is only invalidated by the
/// TTL would serve a stale story for a minute after every edit, which is exactly the bug a reader
/// notices first.
pub async fn invalidate_story(state: &kuytu_core::AppState, story_id: i64) {
    let mut redis = state.redis.clone();
    crate::service::cache::invalidate_story(&mut redis, story_id).await;
}

/// The chapter variant: the story it belongs to is what the public pages show.
pub async fn invalidate_chapter(state: &kuytu_core::AppState, chapter_id: i64) {
    if let Ok(Some(chapter)) = crate::repo::chapter::get_by_id(&state.db, chapter_id).await {
        invalidate_story(state, chapter.story_id).await;
    } else {
        let mut redis = state.redis.clone();
        crate::service::cache::invalidate_lists(&mut redis).await;
    }
}

/// Drop the whole story cache (a taxonomy change can touch any number of stories).
pub async fn invalidate_all_stories(state: &kuytu_core::AppState) {
    let mut redis = state.redis.clone();
    crate::service::cache::invalidate_all(&mut redis).await;
}
