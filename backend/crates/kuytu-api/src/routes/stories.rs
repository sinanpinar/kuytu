//! `/api/v1/stories` — the public catalog and the author's first write.
//!
//! Chapters, submit/withdraw/unpublish and the studio lists are W4b; this module is the pair the
//! catalog and the story page need, plus draft creation.

use axum::Json;
use axum::extract::{FromRequestParts, Query, State};
use axum::http::request::Parts;
use axum::response::Response;
use kuytu_core::AppState;
use kuytu_core::error::ApiError;

use serde_json::json;

use crate::dto::common::ErrorEnvelope;
use crate::dto::story::{StoryCreateRequest, StoryDto, StoryListDto};
use crate::extract::settings::Settings;
use crate::extract::verified::VerifiedUser;
use crate::repo::story::StoryFilters;
use crate::repo::user as user_repo;
use crate::routes::{App, Body, IdParam};
use crate::service::auth::user_id_from_bearer;
use crate::service::pagination::{Pagination, RawPagination};
use crate::service::story as story_service;

/// The listing query, parsed from raw pairs.
///
/// It cannot be a derived `Deserialize` struct: `category` and `tag` are **repeatable** query
/// parameters (`?category=1&category=2`), which is how the frontend asks for "both of these".
/// Parsing the pairs keeps that working while every other value stays a single string.
#[derive(Debug, Default)]
pub struct StoryListQuery {
    /// The search box value; every word must match somewhere (AND across words).
    pub q: Option<String>,
    /// Category ids from repeated `category=` parameters.
    pub category: Vec<String>,
    /// Comma-separated category ids, combined with AND.
    pub categories: Option<String>,
    /// Tag slugs from repeated `tag=` parameters.
    pub tag: Vec<String>,
    /// Comma-separated tag slugs, combined with AND.
    pub tags: Option<String>,
    pub sort: Option<String>,
    pub page: RawPagination,
}

impl StoryListQuery {
    /// Split the raw query string into the fields the listing understands.
    pub fn parse(pairs: Vec<(String, String)>) -> Self {
        let mut query = Self::default();
        for (key, value) in pairs {
            match key.as_str() {
                "skip" => query.page.skip = Some(value),
                "limit" => query.page.limit = Some(value),
                "q" => query.q = Some(value),
                "category" => query.category.push(value),
                "categories" => query.categories = Some(value),
                "tag" => query.tag.push(value),
                "tags" => query.tags = Some(value),
                "sort" => query.sort = Some(value),
                _ => {}
            }
        }
        query
    }
}

/// Collect ids from repeated values and the compact comma form; a non-numeric id is a 422.
fn parse_ids(values: &[String], compact: Option<&str>, field: &str) -> Result<Vec<i64>, ApiError> {
    let mut ids: Vec<i64> = Vec::new();
    let compact_parts = compact.into_iter().flat_map(|value| value.split(','));
    for part in values.iter().map(String::as_str).chain(compact_parts) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let id: i64 = part.parse().map_err(|_| {
            ApiError::validation(
                "Input should be a valid integer, unable to parse string as an integer",
            )
            .with_field(field)
        })?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// Collect slugs from repeated values and the compact comma form.
fn parse_slugs(values: &[String], compact: Option<&str>) -> Vec<String> {
    let mut slugs: Vec<String> = Vec::new();
    let compact_parts = compact.into_iter().flat_map(|value| value.split(','));
    for part in values.iter().map(String::as_str).chain(compact_parts) {
        let part = part.trim().to_ascii_lowercase();
        if !part.is_empty() && !slugs.contains(&part) {
            slugs.push(part);
        }
    }
    slugs
}

/// The viewer of a detail read: `Some((id, role))` only when a valid token was sent.
///
/// A missing or invalid token is **not** an error here — the catalog is public — so this extractor
/// answers `None` instead of rejecting. The role comes from the **database row**, not from the
/// token claim, so a demotion takes effect on the next request.
pub struct OptionalViewer(pub Option<(i64, String)>);

impl FromRequestParts<AppState> for OptionalViewer {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(http::header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok());
        let Ok(user_id) = user_id_from_bearer(&state.config, header) else {
            return Ok(Self(None));
        };
        let Ok(Some(user)) = user_repo::get_by_id(&state.db, user_id).await else {
            return Ok(Self(None));
        };
        if user.deleted_at.is_some() {
            return Ok(Self(None));
        }
        Ok(Self(Some((user.id, user.role))))
    }
}

/// `GET /api/v1/stories` — published stories, page by page.
///
/// The body stays a plain list; the total before `skip`/`limit` travels in `X-Total-Count`.
#[utoipa::path(
    get,
    path = "/api/v1/stories",
    tag = "content",
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (bounded by the configured maximum)"),
        ("q" = Option<String>, Query, description = "Search box value; every word must match"),
        ("category" = Option<Vec<i64>>, Query, description = "Category id; repeat for a narrower match"),
        ("categories" = Option<String>, Query, description = "Comma-separated category ids"),
        ("tag" = Option<String>, Query, description = "Tag slug"),
        ("tags" = Option<String>, Query, description = "Comma-separated tag slugs"),
        ("sort" = Option<String>, Query, description = "newest (default), oldest, popular (longest), most_read or most_liked"),
    ),
    responses(
        (status = 200, description = "A page of published stories", body = Vec<StoryListDto>),
        (status = 422, description = "A pagination bound or a filter was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_stories(
    State(state): App,
    Query(pairs): Query<Vec<(String, String)>>,
    Settings(settings): Settings,
) -> Result<Response, ApiError> {
    let query = StoryListQuery::parse(pairs);
    let page = Pagination::from_query(&query.page, &settings, None)?;

    let category_ids = parse_ids(&query.category, query.categories.as_deref(), "categories")?;
    let tag_slugs = parse_slugs(&query.tag, query.tags.as_deref());

    let filters = StoryFilters {
        query: query.q.clone().filter(|value| !value.trim().is_empty()),
        category_ids,
        tag_slugs,
        sort: query.sort.clone().unwrap_or_else(|| "newest".to_owned()),
    };

    let cache_key = crate::service::cache::list_key(
        page.skip,
        page.limit,
        filters.query.as_deref(),
        &filters.category_ids,
        &filters.tag_slugs,
        &filters.sort,
    );
    let mut redis = state.redis.clone();
    let policy = crate::service::cache::CachePolicy::from_config(&state.config);
    if let Some(hit) = crate::service::cache::get(policy, &mut redis, &cache_key).await {
        // A cached page answers exactly like a fresh one, including the total header.
        let items = hit.get("items").cloned().unwrap_or(json!([]));
        let total = hit
            .get("total")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        return Ok(crate::routes::with_total_count(items, total));
    }

    let (items, total) =
        story_service::list_published(&state.db, &filters, page.skip, page.limit).await?;
    crate::service::cache::set(
        policy,
        &mut redis,
        &cache_key,
        &json!({ "items": items, "total": total }),
    )
    .await;

    Ok(crate::routes::with_total_count(items, total))
}

/// `GET /api/v1/stories/{story_id}` — story detail.
#[utoipa::path(
    get,
    path = "/api/v1/stories/{story_id}",
    tag = "content",
    params(("story_id" = i64, Path, description = "Story id")),
    responses(
        (status = 200, description = "The story", body = StoryDto),
        (status = 404, description = "No such story, or it is not published", body = ErrorEnvelope),
        (status = 422, description = "The id is not an integer", body = ErrorEnvelope),
    )
)]
pub async fn get_story(
    State(state): App,
    IdParam(story_id): IdParam,
    viewer: OptionalViewer,
) -> Result<Json<StoryDto>, ApiError> {
    let mut redis = state.redis.clone();
    let policy = crate::service::cache::CachePolicy::from_config(&state.config);
    let key = crate::service::cache::detail_key(story_id);
    if let Some(hit) = crate::service::cache::get(policy, &mut redis, &key).await
        && let Ok(dto) = serde_json::from_value::<StoryDto>(hit)
    {
        return Ok(Json(dto));
    }
    let story = story_service::get_visible(&state.db, story_id, viewer.0).await?;
    // Only a published story is cached: an author's or a moderator's view is not public data.
    if story.status == "published"
        && let Ok(value) = serde_json::to_value(&story)
    {
        crate::service::cache::set(policy, &mut redis, &key, &value).await;
    }
    Ok(Json(story))
}

/// `POST /api/v1/stories` — create a draft.
#[utoipa::path(
    post,
    path = "/api/v1/stories",
    tag = "content",
    security(("bearer" = [])),
    request_body = StoryCreateRequest,
    responses(
        (status = 201, description = "The new draft", body = StoryDto),
        (status = 401, description = "Missing or invalid access token", body = ErrorEnvelope),
        (status = 403, description = "The address is not verified", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn create_story(
    State(state): App,
    VerifiedUser(author_id): VerifiedUser,
    Body(body): Body<StoryCreateRequest>,
) -> Result<(http::StatusCode, Json<StoryDto>), ApiError> {
    let story = story_service::create_draft(&state.db, author_id, &body).await?;
    Ok((http::StatusCode::CREATED, Json(story)))
}

/// `PATCH /api/v1/stories/{story_id}` — edit the details (author only).
#[utoipa::path(
    patch,
    path = "/api/v1/stories/{story_id}",
    tag = "content",
    security(("bearer" = [])),
    request_body = crate::dto::story::StoryUpdateRequest,
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The updated story", body = StoryDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such story", body = ErrorEnvelope),
        (status = 422, description = "The story is not editable, or a field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn update_story(
    State(state): App,
    IdParam(story_id): IdParam,
    VerifiedUser(actor_id): VerifiedUser,
    Body(body): Body<crate::dto::story::StoryUpdateRequest>,
) -> Result<Json<StoryDto>, ApiError> {
    let story = story_service::update(&state.db, story_id, actor_id, &body).await?;
    crate::routes::invalidate_story(&state, story_id).await;
    Ok(Json(story))
}

/// `DELETE /api/v1/stories/{story_id}` — soft-delete the story and its chapters.
#[utoipa::path(
    delete,
    path = "/api/v1/stories/{story_id}",
    tag = "content",
    security(("bearer" = [])),
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "Deleted", body = crate::dto::auth::MessageResponse),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such story", body = ErrorEnvelope),
        (status = 422, description = "The story is published", body = ErrorEnvelope),
    )
)]
pub async fn delete_story(
    State(state): App,
    IdParam(story_id): IdParam,
    VerifiedUser(actor_id): VerifiedUser,
) -> Result<Json<crate::dto::auth::MessageResponse>, ApiError> {
    story_service::delete(&state.db, story_id, actor_id).await?;
    crate::routes::invalidate_story(&state, story_id).await;
    Ok(Json(crate::dto::auth::MessageResponse::new(
        "Story deleted successfully",
    )))
}

/// `POST /api/v1/stories/{story_id}/submit` — send a draft to review.
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/submit",
    tag = "content",
    security(("bearer" = [])),
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The submitted story", body = StoryDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such story", body = ErrorEnvelope),
        (status = 422, description = "The story cannot be submitted", body = ErrorEnvelope),
    )
)]
pub async fn submit_story(
    State(state): App,
    IdParam(story_id): IdParam,
    VerifiedUser(actor_id): VerifiedUser,
) -> Result<Json<StoryDto>, ApiError> {
    let story = story_service::submit(&state.db, story_id, actor_id).await?;
    crate::routes::invalidate_story(&state, story_id).await;
    Ok(Json(story))
}

/// `POST /api/v1/stories/{story_id}/withdraw` — back to draft (author only).
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/withdraw",
    tag = "content",
    security(("bearer" = [])),
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The withdrawn story", body = StoryDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such story", body = ErrorEnvelope),
        (status = 422, description = "The story is not pending review", body = ErrorEnvelope),
    )
)]
pub async fn withdraw_story(
    State(state): App,
    IdParam(story_id): IdParam,
    VerifiedUser(actor_id): VerifiedUser,
) -> Result<Json<StoryDto>, ApiError> {
    let story = story_service::withdraw(&state.db, story_id, actor_id).await?;
    crate::routes::invalidate_story(&state, story_id).await;
    Ok(Json(story))
}

/// `POST /api/v1/stories/{story_id}/unpublish` — hide a published story (author only).
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/unpublish",
    operation_id = "unpublish_story_as_author",
    tag = "content",
    security(("bearer" = [])),
    params(
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The unpublished story", body = StoryDto),
        (status = 403, description = "Not the author", body = ErrorEnvelope),
        (status = 404, description = "No such story", body = ErrorEnvelope),
        (status = 422, description = "The story is not published", body = ErrorEnvelope),
    )
)]
pub async fn unpublish_story(
    State(state): App,
    IdParam(story_id): IdParam,
    VerifiedUser(actor_id): VerifiedUser,
) -> Result<Json<StoryDto>, ApiError> {
    let story = story_service::unpublish(&state.db, story_id, actor_id).await?;
    crate::routes::invalidate_story(&state, story_id).await;
    Ok(Json(story))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_accept_repeats_commas_and_blanks() {
        assert_eq!(
            parse_ids(
                &["12".to_owned(), "45".to_owned()],
                Some("7,12"),
                "categories"
            )
            .unwrap(),
            vec![12, 45, 7]
        );
    }

    #[test]
    fn a_non_numeric_id_names_its_field() {
        let error =
            parse_ids(&["12".to_owned(), "abc".to_owned()], None, "categories").unwrap_err();
        assert_eq!(error.status, http::StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[test]
    fn slugs_are_lowercased_and_deduplicated() {
        assert_eq!(
            parse_slugs(
                &["Slow-Burn".to_owned()],
                Some("slow-burn ,,Enemies-To-Lovers")
            ),
            vec!["slow-burn", "enemies-to-lovers"]
        );
    }
}
