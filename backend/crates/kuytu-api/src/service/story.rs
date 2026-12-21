//! Story rules: the public listing, the visibility rule, and the author's write paths.
//!
//! Two rules shape this module:
//!
//! 1. **An unpublished story answers 404 to everyone but its author and the staff.** 404 and not
//!    403, because a 403 would confirm that the id exists and hand a scraper a map of every draft.
//! 2. **Ownership is decided by the service, not by the route.** The router passes the actor's id;
//!    every write re-reads the story and compares `author_id`, so a second code path cannot forget.

use std::collections::HashSet;

use kuytu_core::error::ApiError;
use serde_json::json;
use sqlx::MySqlPool;

use crate::dto::story::{
    StoryCounts, StoryCreateRequest, StoryDto, StoryListDto, StoryUpdateRequest,
};
use crate::model::story::StoryRow;
use crate::repo::case as case_repo;
use crate::repo::case::CaseState;
use crate::repo::story as story_repo;
use crate::repo::story::{StoryChanges, StoryFilters};
use crate::service::validation;

/// A story may sit in at most three categories; the rule is enforced on write and mirrored in the
/// form, so a crafted request cannot bypass it.
pub const MAX_CATEGORIES: usize = 3;
/// The tag cap mirrors the AI-generation setting's default, so a hand-written story and a generated
/// one are held to the same limit (B-83).
pub const MAX_TAGS: usize = 10;
/// Statuses in which the author may still change the details of a story.
pub const EDITABLE_STATUSES: [&str; 3] = ["draft", "rejected", "unpublished"];
/// Published content is never deleted directly: the author unpublishes it first.
pub const DELETABLE_STATUSES: [&str; 3] = ["draft", "rejected", "unpublished"];

/// The public listing: published stories only, one page at a time.
///
/// Returns the page and the total the same filters match, which is what the `X-Total-Count` header
/// carries so a pager can say "1–12 of 87" without a second request.
pub async fn list_published(
    pool: &MySqlPool,
    filters: &StoryFilters,
    skip: u64,
    limit: u64,
) -> Result<(Vec<StoryListDto>, i64), ApiError> {
    let rows = story_repo::list_published(pool, filters, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = story_repo::count_published(pool, filters)
        .await
        .map_err(ApiError::internal)?;
    Ok((cards(pool, &rows).await?, total))
}

/// Turn rows into cards with their taxonomy and counters, batch queries for the whole page.
///
/// The engagement counters are fetched for the whole page in two grouped queries — a per-row
/// count would make every catalogue page an N+1 (ADR-136).
pub async fn cards(pool: &MySqlPool, rows: &[StoryRow]) -> Result<Vec<StoryListDto>, ApiError> {
    let ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
    let categories = story_repo::categories_for_stories(pool, &ids)
        .await
        .map_err(ApiError::internal)?;
    let tags = story_repo::tags_for_stories(pool, &ids)
        .await
        .map_err(ApiError::internal)?;
    let counts = story_repo::social_counts(pool, &ids)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows
        .iter()
        .map(|row| {
            let (like_count, favorite_count) = counts.get(&row.id).copied().unwrap_or((0, 0));
            StoryListDto::from_row(
                row,
                categories.get(&row.id).map(Vec::as_slice).unwrap_or(&[]),
                tags.get(&row.id).map(Vec::as_slice).unwrap_or(&[]),
                StoryCounts {
                    like_count,
                    favorite_count,
                },
            )
        })
        .collect())
}

/// One story, honouring the unpublished-visibility rule.
///
/// `viewer` is the authenticated account (id + role), or `None` for an anonymous read.
pub async fn get_visible(
    pool: &MySqlPool,
    story_id: i64,
    viewer: Option<(i64, String)>,
) -> Result<StoryDto, ApiError> {
    let row = load(pool, story_id).await?;
    if !can_view_unpublished(&row, &viewer) {
        // 404, not 403: the id must not advertise itself.
        return Err(ApiError::not_found("Story"));
    }
    detail(pool, &row).await
}

/// True when this viewer may read a story that is not published yet.
fn can_view_unpublished(row: &StoryRow, viewer: &Option<(i64, String)>) -> bool {
    if row.status == "published" {
        return true;
    }
    match viewer {
        Some((id, role)) => *id == row.author_id || role == "moderator" || role == "admin",
        None => false,
    }
}

/// Read a live story or answer the documented 404.
pub async fn load(pool: &MySqlPool, story_id: i64) -> Result<StoryRow, ApiError> {
    story_repo::get_by_id(pool, story_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Story"))
}

/// Build the detail payload for an already-loaded row.
pub async fn detail(pool: &MySqlPool, row: &StoryRow) -> Result<StoryDto, ApiError> {
    let categories = story_repo::categories_for_stories(pool, &[row.id])
        .await
        .map_err(ApiError::internal)?;
    let tags = story_repo::tags_for_stories(pool, &[row.id])
        .await
        .map_err(ApiError::internal)?;
    let counts = story_repo::social_counts(pool, &[row.id])
        .await
        .map_err(ApiError::internal)?;
    let (like_count, favorite_count) = counts.get(&row.id).copied().unwrap_or((0, 0));
    Ok(StoryDto::from_row(
        row,
        categories.get(&row.id).map(Vec::as_slice).unwrap_or(&[]),
        tags.get(&row.id).map(Vec::as_slice).unwrap_or(&[]),
        StoryCounts {
            like_count,
            favorite_count,
        },
    ))
}

/// Dedupe, cap and check category/tag ids, returning what may be written.
///
/// The sentences are the Python ones: a retired record and an unknown one are different mistakes,
/// and the form highlights the field either way.
async fn validated_taxonomy(
    pool: &MySqlPool,
    category_ids: Option<&[i64]>,
    tag_ids: Option<&[i64]>,
) -> Result<(Option<Vec<i64>>, Option<Vec<i64>>), ApiError> {
    let categories = match category_ids {
        None => None,
        Some(ids) => {
            let unique = dedupe(ids);
            if unique.len() > MAX_CATEGORIES {
                return Err(
                    ApiError::validation("A story can have at most 3 categories")
                        .with_field("category_ids"),
                );
            }
            let rows = story_repo::existing_categories(pool, &unique)
                .await
                .map_err(ApiError::internal)?;
            let existing: HashSet<i64> = rows.iter().map(|(id, _)| *id).collect();
            let found: HashSet<i64> = rows
                .iter()
                .filter(|(_, is_active)| *is_active)
                .map(|(id, _)| *id)
                .collect();
            if unique.iter().any(|id| !existing.contains(id)) {
                return Err(ApiError::validation("Unknown category").with_field("category_ids"));
            }
            if unique.iter().any(|id| !found.contains(id)) {
                return Err(ApiError::validation("Inactive category cannot be assigned")
                    .with_field("category_ids"));
            }
            Some(unique)
        }
    };

    let tags = match tag_ids {
        None => None,
        Some(ids) => {
            let unique = dedupe(ids);
            if unique.len() > MAX_TAGS {
                return Err(ApiError::validation(format!(
                    "A story can have at most {MAX_TAGS} tags"
                ))
                .with_field("tag_ids"));
            }
            let rows = story_repo::existing_tags(pool, &unique)
                .await
                .map_err(ApiError::internal)?;
            let existing: HashSet<i64> = rows.iter().map(|(id, _)| *id).collect();
            let active: HashSet<i64> = rows
                .iter()
                .filter(|(_, is_active)| *is_active)
                .map(|(id, _)| *id)
                .collect();
            if unique.iter().any(|id| !existing.contains(id)) {
                return Err(ApiError::validation("Unknown tag").with_field("tag_ids"));
            }
            if unique.iter().any(|id| !active.contains(id)) {
                return Err(
                    ApiError::validation("Inactive tag cannot be assigned").with_field("tag_ids")
                );
            }
            Some(unique)
        }
    };
    Ok((categories, tags))
}

/// Drop non-positive and repeated ids, keeping the order the author sent.
fn dedupe(ids: &[i64]) -> Vec<i64> {
    let mut unique: Vec<i64> = Vec::new();
    for id in ids.iter().filter(|id| **id > 0) {
        if !unique.contains(id) {
            unique.push(*id);
        }
    }
    unique
}

/// Refuse text carrying a banned term (literal, case-insensitive, or a case-insensitive regex).
pub async fn check_banned_terms(pool: &MySqlPool, text: &str) -> Result<(), ApiError> {
    let terms = crate::repo::banned_term::all_terms(pool)
        .await
        .map_err(ApiError::internal)?;
    let lowered = text.to_lowercase();
    for (term, is_regex) in terms {
        let hit = if is_regex {
            regex::RegexBuilder::new(&term)
                .case_insensitive(true)
                .build()
                .map(|pattern| pattern.is_match(text))
                .unwrap_or(false)
        } else {
            lowered.contains(&term.to_lowercase())
        };
        if hit {
            return Err(ApiError::validation("Content contains prohibited terms"));
        }
    }
    Ok(())
}

/// Sanitise a single-line field and enforce its length, naming the field.
fn clean_line(value: &str, field: &str, max: usize) -> Result<String, ApiError> {
    let cleaned = validation::sanitize_line(value)
        .map_err(|message| ApiError::validation(message).with_field(field))?;
    if cleaned.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field(field),
        );
    }
    if cleaned.chars().count() > max {
        return Err(
            ApiError::validation(format!("String should have at most {max} characters"))
                .with_field(field),
        );
    }
    Ok(cleaned)
}

/// Sanitise a multiline field.
fn clean_text(value: &str, field: &str) -> Result<String, ApiError> {
    validation::sanitize_multiline(value)
        .map_err(|message| ApiError::validation(message).with_field(field))
}

/// Sanitise an absolute http(s) URL; `javascript:` and friends are refused by the sanitiser.
fn clean_url(value: &str, field: &str) -> Result<String, ApiError> {
    let cleaned = validation::sanitize_line(value)
        .map_err(|message| ApiError::validation(message).with_field(field))?;
    if !cleaned.starts_with("http://") && !cleaned.starts_with("https://") {
        return Err(ApiError::validation("URL must be an absolute http(s) URL").with_field(field));
    }
    Ok(cleaned)
}

/// Create a draft story and attach its taxonomy.
pub async fn create_draft(
    pool: &MySqlPool,
    author_id: i64,
    body: &StoryCreateRequest,
) -> Result<StoryDto, ApiError> {
    let title = clean_line(&body.title, "title", 255)?;
    check_banned_terms(pool, &title).await?;
    let description = match body.description.as_deref() {
        Some(value) if !value.trim().is_empty() => {
            let cleaned = clean_text(value, "description")?;
            check_banned_terms(pool, &cleaned).await?;
            Some(cleaned)
        }
        _ => None,
    };
    let cover_url = match body.cover_url.as_deref() {
        Some(value) if !value.trim().is_empty() => Some(clean_url(value, "cover_url")?),
        _ => None,
    };

    let (category_ids, tag_ids) =
        validated_taxonomy(pool, body.category_ids.as_deref(), body.tag_ids.as_deref()).await?;

    let row = story_repo::create_draft(
        pool,
        author_id,
        &title,
        description.as_deref(),
        cover_url.as_deref(),
        body.is_ai_generated,
    )
    .await
    .map_err(ApiError::internal)?;

    if let Some(ids) = category_ids.filter(|ids| !ids.is_empty()) {
        story_repo::set_categories(pool, row.id, &ids)
            .await
            .map_err(ApiError::internal)?;
    }
    if let Some(ids) = tag_ids.filter(|ids| !ids.is_empty()) {
        story_repo::set_tags(pool, row.id, &ids)
            .await
            .map_err(ApiError::internal)?;
    }

    get_visible(pool, row.id, Some((author_id, "user".to_owned()))).await
}

/// Edit a story's details (author only, and only while it is editable).
pub async fn update(
    pool: &MySqlPool,
    story_id: i64,
    actor_id: i64,
    body: &StoryUpdateRequest,
) -> Result<StoryDto, ApiError> {
    let story = load(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden("You can only edit your own stories"));
    }
    if !EDITABLE_STATUSES.contains(&story.status.as_str()) {
        return Err(ApiError::validation(
            "Only draft, rejected or unpublished stories can be edited",
        ));
    }

    let title = match body.title.as_deref() {
        Some(value) => Some(clean_line(value, "title", 255)?),
        None => None,
    };
    let description = match body.description.as_deref() {
        Some(value) if value.trim().is_empty() => Some(None),
        Some(value) => Some(Some(clean_text(value, "description")?)),
        None => None,
    };
    let cover_url = match body.cover_url.as_deref() {
        Some(value) if value.trim().is_empty() => Some(None),
        Some(value) => Some(Some(clean_url(value, "cover_url")?)),
        None => None,
    };
    let (category_ids, tag_ids) =
        validated_taxonomy(pool, body.category_ids.as_deref(), body.tag_ids.as_deref()).await?;

    story_repo::update(
        pool,
        story_id,
        &StoryChanges {
            title,
            description,
            cover_url,
            is_ai_generated: body.is_ai_generated,
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?;

    // `Some([])` clears the set; `None` leaves it alone.
    if let Some(ids) = category_ids {
        story_repo::set_categories(pool, story_id, &ids)
            .await
            .map_err(ApiError::internal)?;
    }
    if let Some(ids) = tag_ids {
        story_repo::set_tags(pool, story_id, &ids)
            .await
            .map_err(ApiError::internal)?;
    }

    get_visible(pool, story_id, Some((actor_id, "user".to_owned()))).await
}

/// Soft-delete a story and its chapters (author only).
pub async fn delete(pool: &MySqlPool, story_id: i64, actor_id: i64) -> Result<(), ApiError> {
    let story = load(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden("You can only delete your own stories"));
    }
    if !DELETABLE_STATUSES.contains(&story.status.as_str()) {
        return Err(ApiError::validation(
            "Unpublish the story before deleting it",
        ));
    }
    let now = chrono::Utc::now().naive_utc();
    // Cascade first: a deleted story must not keep readable chapters behind.
    crate::repo::chapter::soft_delete_by_story(pool, story_id, now)
        .await
        .map_err(ApiError::internal)?;
    story_repo::update(
        pool,
        story_id,
        &StoryChanges {
            deleted_at: Some(Some(now)),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "story_delete",
        "story",
        story_id,
        &json!({ "status": story.status }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(())
}

/// Submit a draft (or a rejected/unpublished story) for review.
pub async fn submit(pool: &MySqlPool, story_id: i64, actor_id: i64) -> Result<StoryDto, ApiError> {
    let story = load(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden("You can only submit your own stories"));
    }
    if !EDITABLE_STATUSES.contains(&story.status.as_str()) {
        return Err(ApiError::validation(
            "Only draft, rejected or unpublished stories can be submitted for review",
        ));
    }
    let chapter_count = crate::repo::chapter::count_by_story(pool, story_id)
        .await
        .map_err(ApiError::internal)?;
    if chapter_count == 0 {
        return Err(ApiError::validation(
            "Story must have at least one chapter before submission",
        ));
    }

    // Every submission is a new revision: a review or decision that carries an older revision is
    // refused, so a stale automated decision can never override this one.
    let now = chrono::Utc::now().naive_utc();
    let submitted = story_repo::update(
        pool,
        story_id,
        &StoryChanges {
            status: Some("pending_review".to_owned()),
            submitted_at: Some(Some(now)),
            author_declaration_at: Some(Some(now)),
            reject_reason: Some(None),
            rejected_at: Some(None),
            submission_revision: Some(story.submission_revision + 1),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Story"))?;

    case_repo::set_state(pool, "story", story_id, &CaseState::fresh())
        .await
        .map_err(ApiError::internal)?;

    // Same transaction-less discipline as the Python service: nothing is queued when n8n is off.
    let word_count = crate::repo::chapter::sum_word_count(pool, story_id)
        .await
        .map_err(ApiError::internal)?;
    queue_story_submitted(pool, &submitted, chapter_count, word_count).await?;

    detail(pool, &submitted).await
}

/// The tag ids currently attached (the outbox payload wants them sorted).
async fn current_tag_ids(pool: &MySqlPool, story_id: i64) -> Result<Vec<i64>, ApiError> {
    let tags = story_repo::tags_for_stories(pool, &[story_id])
        .await
        .map_err(ApiError::internal)?;
    let mut ids: Vec<i64> = tags
        .get(&story_id)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|t| t.id)
        .collect();
    ids.sort_unstable();
    Ok(ids)
}

/// Queue `story.submitted` when the automation integration is enabled.
async fn queue_story_submitted(
    pool: &MySqlPool,
    story: &StoryRow,
    chapter_count: i64,
    word_count: i64,
) -> Result<(), ApiError> {
    if !crate::repo::settings::integration_enabled(pool, "n8n")
        .await
        .map_err(ApiError::internal)?
    {
        return Ok(());
    }
    let mut category_ids: Vec<i64> = story_repo::categories_for_stories(pool, &[story.id])
        .await
        .map_err(ApiError::internal)?
        .get(&story.id)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|c| c.id)
        .collect();
    category_ids.sort_unstable();
    let data = json!({
        "story_id": story.id,
        "author_id": story.author_id,
        "submission_revision": story.submission_revision,
        "status": story.status,
        "submitted_at": rfc3339(story.submitted_at),
        "chapter_count": chapter_count,
        "word_count": word_count,
        "is_ai_generated": story.is_ai_generated,
        "category_ids": category_ids,
        "tag_ids": current_tag_ids(pool, story.id).await?,
        "author_declaration": {
            "declared_at": rfc3339(story.author_declaration_at),
        },
    });
    crate::repo::outbox::enqueue(pool, crate::repo::outbox::STORY_SUBMITTED, &data, None)
        .await
        .map_err(ApiError::internal)?;
    Ok(())
}

/// RFC 3339 UTC with a `Z` suffix and second precision (stable for signatures).
pub fn rfc3339(value: Option<chrono::NaiveDateTime>) -> Option<String> {
    value.map(|stamp| stamp.format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

/// The author's own list: drafts, rejected and unpublished stories included.
pub async fn list_own(
    pool: &MySqlPool,
    author_id: i64,
    skip: u64,
    limit: u64,
) -> Result<Vec<StoryListDto>, ApiError> {
    let rows = story_repo::by_author(pool, author_id, false, "newest", skip, limit)
        .await
        .map_err(ApiError::internal)?;
    cards(pool, &rows).await
}

/// The public author shelf: published stories only, plus the total for `X-Total-Count`.
///
/// `sort` is the same whitelist the catalogue uses (`newest` default, `oldest`, `popular`,
/// `most_read`, `most_liked`) — an unknown value falls back to `newest` inside the repository and
/// is never interpolated (ADR-137).
pub async fn list_by_author(
    pool: &MySqlPool,
    author_id: i64,
    sort: &str,
    skip: u64,
    limit: u64,
) -> Result<(Vec<StoryListDto>, i64), ApiError> {
    let rows = story_repo::by_author(pool, author_id, true, sort, skip, limit)
        .await
        .map_err(ApiError::internal)?;
    let total = story_repo::count_by_author(pool, author_id)
        .await
        .map_err(ApiError::internal)?;
    Ok((cards(pool, &rows).await?, total))
}

/// Withdraw a pending story back to draft; its pending chapters follow.
pub async fn withdraw(
    pool: &MySqlPool,
    story_id: i64,
    actor_id: i64,
) -> Result<StoryDto, ApiError> {
    transition_pending(pool, story_id, actor_id, "draft", "story_withdraw").await
}

/// Hide a published story; its published chapters follow.
pub async fn unpublish(
    pool: &MySqlPool,
    story_id: i64,
    actor_id: i64,
) -> Result<StoryDto, ApiError> {
    transition_pending(
        pool,
        story_id,
        actor_id,
        "unpublished",
        "story_unpublish_author",
    )
    .await
}

/// The shared withdraw/unpublish logic.
///
/// The chapters follow the story. Leaving them pending or published would make the author unable to
/// edit or delete them from the studio, which is exactly the trap the Python service fixed.
async fn transition_pending(
    pool: &MySqlPool,
    story_id: i64,
    actor_id: i64,
    target: &str,
    action: &str,
) -> Result<StoryDto, ApiError> {
    let story = load(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden("You can only change your own stories"));
    }
    let source = if target == "draft" {
        "pending_review"
    } else {
        "published"
    };
    if story.status != source {
        return Err(ApiError::validation(format!(
            "Only {} stories can be changed",
            source.replace('_', " ")
        )));
    }

    let updated = story_repo::update(
        pool,
        story_id,
        &StoryChanges {
            status: Some(target.to_owned()),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Story"))?;
    case_repo::set_state(pool, "story", story_id, &CaseState::fresh())
        .await
        .map_err(ApiError::internal)?;

    // Chapters in the same source state follow the story.
    let filters = crate::repo::chapter::ChapterFilters {
        story_id,
        visible_only: false,
    };
    let chapters = crate::repo::chapter::list_by_story(pool, &filters, 0, 1000)
        .await
        .map_err(ApiError::internal)?;
    for chapter in chapters.iter().filter(|row| row.status == source) {
        crate::repo::chapter::update(
            pool,
            chapter.id,
            &crate::repo::chapter::ChapterChanges {
                status: Some(target.to_owned()),
                ..Default::default()
            },
        )
        .await
        .map_err(ApiError::internal)?;
        case_repo::set_state(pool, "chapter", chapter.id, &CaseState::fresh())
            .await
            .map_err(ApiError::internal)?;
    }

    crate::repo::audit::create(
        pool,
        actor_id,
        action,
        "story",
        story_id,
        &json!({ "from": source, "to": target }),
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::notification::create(
        pool,
        story.author_id,
        "story_status",
        Some(story_id),
        None,
        &json!({ "status": target, "action": action }),
    )
    .await
    .map_err(ApiError::internal)?;

    crate::service::word_count::refresh(pool, story_id).await?;
    detail(pool, &updated).await
}

#[cfg(test)]
mod tests {
    use super::dedupe;

    #[test]
    fn dedupe_drops_non_positive_and_repeated_ids_in_order() {
        assert_eq!(dedupe(&[3, 1, 3, 0, -2, 1]), vec![3, 1]);
    }
}
