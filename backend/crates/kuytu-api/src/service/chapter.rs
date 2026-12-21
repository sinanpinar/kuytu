//! Chapter rules: authoring, the review lifecycle and the reader's visibility.
//!
//! Two behaviours are easy to get wrong and are therefore stated here:
//!
//! 1. **Editing a published chapter is a resubmission.** Readers lose the old text until the edit is
//!    approved again. That is the accepted trade-off of single-version chapters, and it is not an
//!    accident of this implementation.
//! 2. **A chapter in review stays visible in the table of contents as a placeholder** (no body, no
//!    word count) instead of vanishing — the reader keeps their place without seeing unreviewed
//!    words (B-35).

use kuytu_core::error::ApiError;
use serde_json::json;
use sqlx::MySqlPool;

use crate::dto::chapter::{ChapterCreateRequest, ChapterDto, ChapterListDto, ChapterUpdateRequest};
use crate::model::chapter::ChapterRow;
use crate::model::story::StoryRow;
use crate::repo::case as case_repo;
use crate::repo::case::CaseState;
use crate::repo::chapter as chapter_repo;
use crate::repo::chapter::ChapterChanges;
use crate::service::story as story_service;
use crate::service::validation;
use crate::service::word_count;

/// Chapter statuses that may be (re)submitted for review. `unpublished` is included so an author
/// can republish after an unpublish.
const SUBMITTABLE_STATUSES: [&str; 3] = ["draft", "rejected", "unpublished"];
/// Published content is never deleted directly: the author unpublishes it first.
const DELETABLE_STATUSES: [&str; 3] = ["draft", "rejected", "unpublished"];

fn is_staff(viewer: &Option<(i64, String)>) -> bool {
    viewer
        .as_ref()
        .map(|(_, role)| role == "moderator" || role == "admin")
        .unwrap_or(false)
}

/// Read a live story or answer 404.
async fn story_or_404(pool: &MySqlPool, story_id: i64) -> Result<StoryRow, ApiError> {
    story_service::load(pool, story_id).await
}

/// Read a chapter that belongs to this story, or answer 404.
async fn chapter_of_story(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
) -> Result<ChapterRow, ApiError> {
    let chapter = chapter_repo::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none() && row.story_id == story_id)
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    Ok(chapter)
}

/// A chapter is readable once published inside a published story, unless staff or the author.
fn ensure_visible(
    chapter: &ChapterRow,
    story: &StoryRow,
    viewer: &Option<(i64, String)>,
) -> Result<(), ApiError> {
    let is_author = viewer
        .as_ref()
        .map(|(id, _)| *id == story.author_id)
        .unwrap_or(false);
    if is_staff(viewer) || is_author {
        return Ok(());
    }
    if chapter.status != "published" || story.status != "published" {
        return Err(ApiError::not_found("Chapter"));
    }
    Ok(())
}

/// True when the chapter sits behind the paywall at all.
///
/// One definition, used by both read paths: the single-chapter read ([`ensure_unlocked`]) and the
/// table of contents ([`list_by_story`]). If they ever disagreed, one of them would leak.
fn is_paid(chapter: &ChapterRow) -> bool {
    !chapter.is_free && chapter.price_coins > 0
}

/// Paid chapters require a purchase, unless the viewer is the author.
async fn ensure_unlocked(
    pool: &MySqlPool,
    chapter: &ChapterRow,
    story: &StoryRow,
    viewer: &Option<(i64, String)>,
) -> Result<(), ApiError> {
    if !is_paid(chapter) {
        return Ok(());
    }
    let Some((viewer_id, _)) = viewer.as_ref() else {
        // A paid chapter is never free to an anonymous reader.
        return Err(locked(chapter.price_coins));
    };
    if *viewer_id == story.author_id {
        return Ok(());
    }
    // A purchase is what unlocks it; the row is the record, so a second read is a second cheap
    // primary-key lookup rather than a cached permission that could go stale.
    if crate::repo::wallet::unlock(pool, *viewer_id, chapter.id)
        .await
        .map_err(ApiError::internal)?
        .is_some()
    {
        return Ok(());
    }
    Err(locked(chapter.price_coins))
}

/// The 402 a paid chapter answers; the code is contract: the frontend opens the unlock prompt.
fn locked(price: i64) -> ApiError {
    ApiError::new(
        http::StatusCode::PAYMENT_REQUIRED,
        "CHAPTER_LOCKED",
        format!("This chapter is locked. Unlock it for {price} coins."),
    )
}

/// Create a chapter in a story (author only).
pub async fn create(
    pool: &MySqlPool,
    story_id: i64,
    actor_id: i64,
    body: &ChapterCreateRequest,
) -> Result<ChapterDto, ApiError> {
    let story = story_or_404(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden(
            "You can only add chapters to your own stories",
        ));
    }
    let title = clean_line(&body.title, "title", 255)?;
    let content = validation::sanitize_multiline(&body.content)
        .map_err(|message| ApiError::validation(message).with_field("content"))?;
    if content.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("content"),
        );
    }
    let content_warning = match body.content_warning.as_deref() {
        Some(value) if !value.trim().is_empty() => Some(clean_line(value, "content_warning", 255)?),
        _ => None,
    };
    story_service::check_banned_terms(pool, &title).await?;
    story_service::check_banned_terms(pool, &content).await?;

    let ordering = if body.ordering > 0 {
        body.ordering
    } else {
        chapter_repo::next_ordering(pool, story_id)
            .await
            .map_err(ApiError::internal)?
    };
    let row = chapter_repo::create(
        pool,
        story_id,
        &title,
        &content,
        content_warning.as_deref(),
        ordering,
        body.is_free,
        body.price_coins,
        word_count::count_words(&content),
    )
    .await
    .map_err(ApiError::internal)?;
    word_count::refresh(pool, story_id).await?;
    Ok(ChapterDto::from_row(&row))
}

/// Edit a chapter; editing a published one resubmits it.
pub async fn update(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    actor_id: i64,
    body: &ChapterUpdateRequest,
) -> Result<ChapterDto, ApiError> {
    let chapter = chapter_of_story(pool, story_id, chapter_id).await?;
    let story = story_or_404(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden("You can only edit your own chapters"));
    }

    let title = match body.title.as_deref() {
        Some(value) => Some(clean_line(value, "title", 255)?),
        None => None,
    };
    let content = match body.content.as_deref() {
        Some(value) => {
            let cleaned = validation::sanitize_multiline(value)
                .map_err(|message| ApiError::validation(message).with_field("content"))?;
            story_service::check_banned_terms(pool, &cleaned).await?;
            Some(cleaned)
        }
        None => None,
    };
    let content_warning = match body.content_warning.as_deref() {
        Some(value) if value.trim().is_empty() => Some(None),
        Some(value) => Some(Some(clean_line(value, "content_warning", 255)?)),
        None => None,
    };

    let changes = ChapterChanges {
        title,
        content: content.clone(),
        content_warning,
        ordering: body.ordering,
        is_free: body.is_free,
        price_coins: body.price_coins,
        word_count: content.as_deref().map(word_count::count_words),
        ..Default::default()
    };
    if changes.is_empty() {
        return Ok(ChapterDto::from_row(&chapter));
    }
    let was_published = chapter.status == "published";
    let previous_word_count = if was_published {
        Some(chapter.word_count)
    } else {
        None
    };
    let updated = chapter_repo::update(pool, chapter_id, &changes)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Chapter"))?;

    if was_published {
        // The edit *is* the resubmission.
        return resubmit(pool, &story, &updated, "edited", previous_word_count).await;
    }
    word_count::refresh(pool, story_id).await?;
    Ok(ChapterDto::from_row(&updated))
}

/// The rest of the chapter surface: reads, the review lifecycle and the autosave pair.
pub async fn get_by_id(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    viewer: Option<(i64, String)>,
) -> Result<ChapterDto, ApiError> {
    let chapter = chapter_of_story(pool, story_id, chapter_id).await?;
    let story = story_or_404(pool, story_id).await?;
    ensure_visible(&chapter, &story, &viewer)?;
    ensure_unlocked(pool, &chapter, &story, &viewer).await?;
    Ok(ChapterDto::from_row(&chapter))
}

/// The table of contents: everything for the author/staff, a filtered list for readers.
///
/// The visibility filter lives in the query, not in a `.filter()` afterwards (ADR-119): a `LIMIT`
/// applied before it handed a reader a short page and repeated a row on the next one. `total` is
/// the count under the **same** predicate, which is what lets the reader's proxy tell "no such
/// chapter" from "a later page" instead of guessing from a full page.
pub async fn list_by_story(
    pool: &MySqlPool,
    story_id: i64,
    viewer: Option<(i64, String)>,
    skip: u64,
    limit: u64,
) -> Result<(Vec<ChapterListDto>, i64), ApiError> {
    let story = story_or_404(pool, story_id).await?;
    let is_author = viewer
        .as_ref()
        .map(|(id, _)| *id == story.author_id)
        .unwrap_or(false);
    // The author and staff see drafts; a reader sees the published table of contents — and only
    // once the story itself is published.
    let full_view = is_staff(&viewer) || is_author;
    if !full_view && story.status != "published" {
        return Err(ApiError::not_found("Story"));
    }

    let filters = chapter_repo::ChapterFilters {
        story_id,
        visible_only: !full_view,
    };
    let rows = chapter_repo::list_by_story(pool, &filters, skip, limit)
        .await
        .map_err(ApiError::internal)?;

    if full_view {
        let total = chapter_repo::count_by_filters(pool, &filters)
            .await
            .map_err(ApiError::internal)?;
        let items: Vec<ChapterListDto> = rows.iter().map(ChapterListDto::from_row).collect();
        return Ok((items, total));
    }

    // A paid chapter's body is the product: the list carries metadata for it and nothing else. The
    // purchases are read for the whole page in one query — asking per row would make the table of
    // contents an N+1, and this runs on every story view.
    let unlocked = match viewer.as_ref().map(|(id, _)| *id) {
        Some(viewer_id) => {
            let paid_ids: Vec<i64> = rows
                .iter()
                .filter(|row| is_paid(row))
                .map(|row| row.id)
                .collect();
            crate::repo::wallet::unlocked_chapter_ids(pool, viewer_id, &paid_ids)
                .await
                .map_err(ApiError::internal)?
        }
        // Nothing is unlocked for an anonymous reader.
        None => Default::default(),
    };

    let total = chapter_repo::count_by_filters(pool, &filters)
        .await
        .map_err(ApiError::internal)?;
    let items: Vec<ChapterListDto> = rows
        .iter()
        .map(|row| {
            if row.status == "pending_review" {
                ChapterListDto::placeholder(row)
            } else if is_paid(row) && !unlocked.contains(&row.id) {
                ChapterListDto::locked(row)
            } else {
                ChapterListDto::from_row(row)
            }
        })
        .collect();
    Ok((items, total))
}

/// Queue a draft/rejected chapter for review (author only).
pub async fn submit(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    actor_id: i64,
) -> Result<ChapterDto, ApiError> {
    let chapter = chapter_of_story(pool, story_id, chapter_id).await?;
    let story = story_or_404(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden("You can only submit your own stories"));
    }
    if chapter.status == "published" {
        return Err(ApiError::validation(
            "A published chapter is resubmitted by editing it",
        ));
    }
    if !SUBMITTABLE_STATUSES.contains(&chapter.status.as_str()) {
        return Err(ApiError::validation(
            "Only draft, rejected or unpublished chapters can be submitted",
        ));
    }
    resubmit(pool, &story, &chapter, "created", None).await
}

/// Move a chapter to `pending_review`, bump its revision and queue the event.
async fn resubmit(
    pool: &MySqlPool,
    story: &StoryRow,
    chapter: &ChapterRow,
    reason: &str,
    previous_published_word_count: Option<i64>,
) -> Result<ChapterDto, ApiError> {
    let previous_status = chapter.status.clone();
    let now = chrono::Utc::now().naive_utc();
    let submitted = chapter_repo::update(
        pool,
        chapter.id,
        &ChapterChanges {
            status: Some("pending_review".to_owned()),
            submitted_at: Some(Some(now)),
            author_declaration_at: Some(Some(now)),
            submission_revision: Some(chapter.submission_revision + 1),
            reject_reason: Some(None),
            rejected_at: Some(None),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Chapter"))?;

    // A resubmission resets the case (ADR-047).
    case_repo::set_state(pool, "chapter", chapter.id, &CaseState::fresh())
        .await
        .map_err(ApiError::internal)?;
    queue_chapter_submitted(
        pool,
        story,
        &submitted,
        reason,
        &previous_status,
        previous_published_word_count,
    )
    .await?;
    word_count::refresh(pool, chapter.story_id).await?;
    Ok(ChapterDto::from_row(&submitted))
}

/// Queue `chapter.submitted` when n8n is enabled and the story is published.
///
/// A chapter is reviewed on its own only once its story is published — `service::review::
/// resolve_target` refuses anything else with `409 "A chapter is reviewed on its own only once its
/// story is published"`, and an unpublished story is reviewed as a whole by `story.submitted`
/// (ADR-146). Speaking before that would only make the workflow spend a model call on a review the
/// backend rejects. When the story is published later, the new chapter is submitted on its own
/// (`POST /stories/{id}/chapters/{cid}/submit`) and this function queues the event then.
async fn queue_chapter_submitted(
    pool: &MySqlPool,
    story: &StoryRow,
    chapter: &ChapterRow,
    reason: &str,
    previous_status: &str,
    previous_published_word_count: Option<i64>,
) -> Result<(), ApiError> {
    if story.status != "published" {
        return Ok(());
    }
    if !crate::repo::settings::integration_enabled(pool, "n8n")
        .await
        .map_err(ApiError::internal)?
    {
        return Ok(());
    }
    let data = json!({
        "story_id": story.id,
        "chapter_id": chapter.id,
        "author_id": story.author_id,
        "chapter_revision": chapter.submission_revision,
        "reason": reason,
        "previous_status": previous_status,
        "chapter_status": chapter.status,
        "ordering": chapter.ordering,
        "title": chapter.title,
        "word_count": chapter.word_count,
        "previous_published_word_count": previous_published_word_count,
        "is_free": chapter.is_free,
        "price_coins": chapter.price_coins,
        "content_warning": chapter.content_warning,
        "story": { "status": story.status },
        "author_declaration": {
            "declared_at": story_service::rfc3339(chapter.author_declaration_at),
        },
        "submitted_at": story_service::rfc3339(chapter.submitted_at),
    });
    crate::repo::outbox::enqueue(pool, crate::repo::outbox::CHAPTER_SUBMITTED, &data, None)
        .await
        .map_err(ApiError::internal)?;
    Ok(())
}

/// Soft-delete a chapter (author only; published content is unpublished first).
pub async fn soft_delete(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    actor_id: i64,
) -> Result<(), ApiError> {
    let chapter = chapter_of_story(pool, story_id, chapter_id).await?;
    let story = story_or_404(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden("You can only delete your own chapters"));
    }
    if !DELETABLE_STATUSES.contains(&chapter.status.as_str()) {
        return Err(ApiError::validation(
            "Unpublish the chapter before deleting it",
        ));
    }
    let now = chrono::Utc::now().naive_utc();
    chapter_repo::update(
        pool,
        chapter_id,
        &ChapterChanges {
            deleted_at: Some(Some(now)),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        "chapter_delete",
        "chapter",
        chapter_id,
        &json!({ "story_id": story_id, "status": chapter.status }),
    )
    .await
    .map_err(ApiError::internal)?;
    word_count::refresh(pool, story_id).await?;
    Ok(())
}

/// Withdraw a pending chapter back to draft (author only).
pub async fn withdraw(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    actor_id: i64,
) -> Result<ChapterDto, ApiError> {
    transition(
        pool,
        story_id,
        chapter_id,
        actor_id,
        "draft",
        "chapter_withdraw",
    )
    .await
}

/// Unpublish a published chapter (author only).
pub async fn unpublish(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    actor_id: i64,
) -> Result<ChapterDto, ApiError> {
    transition(
        pool,
        story_id,
        chapter_id,
        actor_id,
        "unpublished",
        "chapter_unpublish_author",
    )
    .await
}

async fn transition(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    actor_id: i64,
    target: &str,
    action: &str,
) -> Result<ChapterDto, ApiError> {
    let chapter = chapter_of_story(pool, story_id, chapter_id).await?;
    let story = story_or_404(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden("You can only change your own stories"));
    }
    let source = if target == "draft" {
        "pending_review"
    } else {
        "published"
    };
    if chapter.status != source {
        return Err(ApiError::validation(format!(
            "Only {} chapters can be changed",
            source.replace('_', " ")
        )));
    }
    let updated = chapter_repo::update(
        pool,
        chapter_id,
        &ChapterChanges {
            status: Some(target.to_owned()),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Chapter"))?;
    case_repo::set_state(pool, "chapter", chapter_id, &CaseState::fresh())
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        actor_id,
        action,
        "chapter",
        chapter_id,
        &json!({ "story_id": story_id, "from": source, "to": target }),
    )
    .await
    .map_err(ApiError::internal)?;
    crate::repo::notification::create(
        pool,
        story.author_id,
        "chapter_status",
        Some(story_id),
        Some(chapter_id),
        &json!({ "status": target, "action": action }),
    )
    .await
    .map_err(ApiError::internal)?;
    word_count::refresh(pool, story_id).await?;
    Ok(ChapterDto::from_row(&updated))
}

/// Store an autosave (author only) and return the new version.
pub async fn save_autosave(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    actor_id: i64,
    content: &str,
) -> Result<crate::dto::chapter::AutosaveSavedDto, ApiError> {
    chapter_of_story(pool, story_id, chapter_id).await?;
    let story = story_or_404(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden(
            "You can only autosave your own stories",
        ));
    }
    let cleaned = validation::sanitize_multiline(content)
        .map_err(|message| ApiError::validation(message).with_field("content"))?;
    let row = chapter_repo::autosave_save(pool, chapter_id, &cleaned)
        .await
        .map_err(ApiError::internal)?;
    Ok(crate::dto::chapter::AutosaveSavedDto {
        version: row.version,
        saved_at: row.updated_at.format("%Y-%m-%dT%H:%M:%S%.6f").to_string(),
    })
}

/// Read the autosave of a chapter (author only); `None` when nothing was saved yet.
pub async fn get_autosave(
    pool: &MySqlPool,
    story_id: i64,
    chapter_id: i64,
    actor_id: i64,
) -> Result<Option<crate::dto::chapter::AutosaveDto>, ApiError> {
    chapter_of_story(pool, story_id, chapter_id).await?;
    let story = story_or_404(pool, story_id).await?;
    if story.author_id != actor_id {
        return Err(ApiError::forbidden(
            "You can only read the draft of your own stories",
        ));
    }
    Ok(chapter_repo::autosave_get(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .map(|row| crate::dto::chapter::AutosaveDto {
            content: row.content,
            version: row.version,
            saved_at: row.updated_at.format("%Y-%m-%dT%H:%M:%S%.6f").to_string(),
        }))
}

/// Sanitise a single-line field and enforce its length.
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
