//! The story view counter (ADR-136).
//!
//! A view is a reader opening a **readable** chapter of a published story; the route counts it only
//! after visibility and the paywall have passed. Four rules make the number honest:
//!
//! 1. **One visitor counts once per story per day.** A Redis `SET … NX EX 86400` keyed by a digest
//!    of the viewer is the gate; the database increment only runs when that key was created.
//! 2. **The digest never stores an address.** A signed-in viewer is hashed by id; an anonymous one
//!    by the rate limiter's client rule plus the user agent — the raw values exist only as hash
//!    input, so the Redis key never carries an address.
//! 3. **The author and the staff do not count.** Opening your own story, or previewing one from the
//!    moderation queue, is not readership.
//! 4. **Best effort, fail closed.** A Redis outage skips the count instead of counting every
//!    request; neither outcome ever turns a readable chapter into an error.

use ::redis::aio::ConnectionManager;
use sha2::{Digest, Sha256};
use sqlx::MySqlPool;

use crate::model::story::StoryRow;

/// How long one visitor's read of one story is remembered before it can count again.
pub const DEDUPE_WINDOW_SECONDS: i64 = 86_400;

/// The Redis prefix of the dedupe keys.
const KEY_PREFIX: &str = "stories:views:";

/// A stable, non-reversible visitor identity for the dedupe gate.
///
/// Signed-in viewers are hashed by user id (so two devices count once); anonymous ones by the
/// client identifier the rate limiter already uses plus the user agent (so a shared address behind
/// NAT still counts per browser).
pub fn visitor_digest(user_id: Option<i64>, client: &str, user_agent: &str) -> String {
    let mut hasher = Sha256::new();
    match user_id {
        Some(id) => {
            hasher.update(b"user:");
            hasher.update(id.to_string().as_bytes());
        }
        None => {
            hasher.update(b"anon:");
            hasher.update(client.as_bytes());
            hasher.update(b"|");
            hasher.update(user_agent.as_bytes());
        }
    }
    let digest = hasher.finalize();
    hex::encode(&digest[..16])
}

/// Whether this read is a reader opening a published story.
///
/// The author's own read and a staff preview are excluded on purpose: they would turn the
/// moderation queue into a view farm.
pub fn counts_as_view(story: &StoryRow, viewer: &Option<(i64, String)>) -> bool {
    if story.status != "published" {
        return false;
    }
    match viewer {
        Some((id, role)) => *id != story.author_id && role != "moderator" && role != "admin",
        None => true,
    }
}

/// Count one read, at most once per visitor per window; answers whether the counter moved.
///
/// A Redis failure skips the count (fail closed: counting every request during an outage would
/// inflate the counter) and a database failure is logged and swallowed.
pub async fn record(
    pool: &MySqlPool,
    redis: &mut ConnectionManager,
    story_id: i64,
    visitor: &str,
) -> bool {
    let key = format!("{KEY_PREFIX}{story_id}:{visitor}");
    let fresh: Result<Option<String>, _> = ::redis::cmd("SET")
        .arg(&key)
        .arg("1")
        .arg("NX")
        .arg("EX")
        .arg(DEDUPE_WINDOW_SECONDS)
        .query_async(redis)
        .await;
    match fresh {
        Ok(Some(_)) => {}
        Ok(None) => return false,
        Err(error) => {
            tracing::warn!(error = %error, story_id, "story view: Redis unavailable, skipping");
            return false;
        }
    }

    match sqlx::query(
        "UPDATE stories SET view_count = view_count + 1 WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(story_id)
    .execute(pool)
    .await
    {
        Ok(result) => result.rows_affected() == 1,
        Err(error) => {
            tracing::warn!(error = %error, story_id, "story view: increment failed");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn published_story(author_id: i64) -> StoryRow {
        StoryRow {
            id: 7,
            author_id,
            title: "A title".to_owned(),
            description: None,
            cover_url: None,
            status: "published".to_owned(),
            word_count: 100,
            view_count: 0,
            is_ai_generated: false,
            author_declaration_at: None,
            submitted_at: None,
            published_at: None,
            rejected_at: None,
            reject_reason: None,
            submission_revision: 1,
            created_at: Default::default(),
            updated_at: Default::default(),
            deleted_at: None,
            ai_status: "unreviewed".to_owned(),
            priority: "normal".to_owned(),
            assigned_to_id: None,
            resolved_by_id: None,
            resolved_at: None,
            ai_human_agreed: None,
        }
    }

    #[test]
    fn a_signed_in_visitor_is_hashed_by_id_and_an_anonymous_one_by_client_and_agent() {
        let signed_in = visitor_digest(Some(42), "203.0.113.9", "Mozilla/5.0");
        assert_eq!(signed_in, visitor_digest(Some(42), "198.51.100.1", "Other"));
        assert_ne!(
            signed_in,
            visitor_digest(Some(43), "203.0.113.9", "Mozilla/5.0")
        );

        let anonymous = visitor_digest(None, "203.0.113.9", "Mozilla/5.0");
        assert_eq!(
            anonymous,
            visitor_digest(None, "203.0.113.9", "Mozilla/5.0")
        );
        assert_ne!(anonymous, visitor_digest(None, "203.0.113.9", "Other"));
        // A hash, not the address: the raw address must not appear in the key.
        assert!(!anonymous.contains("203.0.113.9"));
    }

    #[test]
    fn only_a_reader_reading_a_published_story_counts() {
        let story = published_story(10);
        assert!(counts_as_view(&story, &None));
        assert!(counts_as_view(&story, &Some((11, "user".to_owned()))));
        assert!(!counts_as_view(&story, &Some((10, "user".to_owned()))));
        assert!(!counts_as_view(&story, &Some((99, "admin".to_owned()))));
        assert!(!counts_as_view(&story, &Some((99, "moderator".to_owned()))));

        let draft = StoryRow {
            status: "draft".to_owned(),
            ..published_story(10)
        };
        assert!(!counts_as_view(&draft, &None));
    }
}
