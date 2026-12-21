//! The one place that keeps `stories.word_count` in sync.
//!
//! `word_count` is denormalised: the story response embeds a total that is really the sum over its
//! chapters, so every path that changes a chapter must recompute it. That rule used to live in three
//! Python services with three copies, and only one of them flushed. One implementation here means a
//! new code path cannot invent a fourth.
//!
//! **The rule.** A published story counts only its *published* chapters, so a chapter under review
//! never inflates the public counter or the `sort=popular` ranking. While the story is not
//! published nothing is public yet, so every live chapter counts — that is what the author sees.

use kuytu_core::error::ApiError;
use sqlx::MySqlPool;

use crate::model::story::StoryRow;
use crate::repo::chapter as chapter_repo;
use crate::repo::story as story_repo;

/// The total a story should carry, given its status.
pub async fn expected_total(pool: &MySqlPool, story: &StoryRow) -> sqlx::Result<i64> {
    if story.status == "published" {
        chapter_repo::sum_published_word_count(pool, story.id).await
    } else {
        chapter_repo::sum_word_count(pool, story.id).await
    }
}

/// Recompute and store the story's word count, returning the value written.
///
/// A missing or deleted story is a no-op rather than an error: a race with a delete leaves nothing
/// to keep consistent, and failing the caller's request over it would be wrong.
pub async fn refresh(pool: &MySqlPool, story_id: i64) -> Result<Option<i64>, ApiError> {
    let story = story_repo::get_by_id(pool, story_id)
        .await
        .map_err(ApiError::internal)?;
    let Some(story) = story.filter(|row| row.deleted_at.is_none()) else {
        return Ok(None);
    };
    let total = expected_total(pool, &story)
        .await
        .map_err(ApiError::internal)?;
    story_repo::update(
        pool,
        story_id,
        &story_repo::StoryChanges {
            word_count: Some(total),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(Some(total))
}

/// Count words the way a reader sees them: whitespace-separated tokens.
pub fn count_words(text: &str) -> i64 {
    text.split_whitespace().count() as i64
}

#[cfg(test)]
mod tests {
    use super::count_words;

    #[test]
    fn words_are_whitespace_separated_tokens() {
        assert_eq!(count_words("one two three"), 3);
        assert_eq!(count_words("  spaced\n\n out \t text "), 3);
        assert_eq!(count_words(""), 0);
    }
}
