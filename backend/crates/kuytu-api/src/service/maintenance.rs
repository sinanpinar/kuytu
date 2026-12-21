//! The fixture sweep: delete every row the automated suites wrote.
//!
//! Rust replacement for `app/services/maintenance.py::delete_e2e_data` (ADR-069). It exists
//! because the browser suite cannot clean up after itself when it fails mid-run, and because the
//! API suite needs its `e2e_` fixtures gone before the next run.
//!
//! One rule shapes the whole file: **children before parents**. Most foreign keys are `RESTRICT`,
//! so the order below is the deletion order, and a missed row fails the sweep loudly instead of
//! silently orphaning a table. `ai_story_jobs` is deliberately absent — its `user_id` key is
//! `ON DELETE CASCADE` and its `story_id` / `coin_transaction_id` keys are `ON DELETE SET NULL`,
//! so deleting the account and the story cleans it up without a statement here.
//!
//! The SQL is assembled with [`QueryBuilder`] (ADR-061): the statement prefixes are literals in
//! this file and every id, address and pattern is bound.

use std::collections::BTreeMap;

use sqlx::{MySql, MySqlPool, QueryBuilder, Transaction};

/// The marker the suites put on everything they own.
pub const DEFAULT_PREFIX: &str = "e2e_";

/// What the sweep should delete.
#[derive(Debug, Default)]
pub struct PurgeOptions<'a> {
    /// Rows whose identifying text starts with this marker.
    pub prefix: &'a str,
    /// Addresses that must survive the sweep (the bootstrap admin).
    pub keep_emails: Vec<String>,
    /// Drop **every** queued outbox row, not just the ones the purged fixtures queued.
    ///
    /// Correct only on a stack where every event is a fixture (the isolated test stack). Events
    /// that reference a purged story or account are removed either way, so a shared stack keeps its
    /// own deliveries and loses only the run's.
    pub include_outbox: bool,
    /// Delete exactly these accounts and ignore `prefix` entirely.
    pub target_ids: Vec<i64>,
}

impl<'a> PurgeOptions<'a> {
    /// The default sweep: everything carrying `e2e_`, nothing kept.
    pub fn new(prefix: &'a str) -> Self {
        Self {
            prefix,
            keep_emails: Vec::new(),
            include_outbox: false,
            target_ids: Vec::new(),
        }
    }
}

/// Escape LIKE wildcards in the marker and anchor it at the start of the value.
fn like_prefix(prefix: &str) -> String {
    let mut escaped = String::with_capacity(prefix.len() + 1);
    for character in prefix.chars() {
        if matches!(character, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped.push('%');
    escaped
}

/// `prefix` with underscores turned into dashes, for slug columns (`e2e-story`).
fn slug_prefix(prefix: &str) -> String {
    like_prefix(&prefix.replace('_', "-"))
}

/// Run one `DELETE` and return the affected row count.
///
/// `statement` is the literal `DELETE FROM `table` WHERE ` prefix; the closure appends the
/// predicate. Keeping the prefix at the call site means a reader can still see the statement.
async fn delete(
    tx: &mut Transaction<'_, MySql>,
    statement: &'static str,
    build: impl FnOnce(&mut QueryBuilder<MySql>),
) -> Result<u64, sqlx::Error> {
    let mut builder = QueryBuilder::new(statement);
    build(&mut builder);
    let result = builder.build().execute(&mut **tx).await?;
    Ok(result.rows_affected())
}

/// Run one `SELECT <id>` and collect the ids.
async fn select_ids(
    tx: &mut Transaction<'_, MySql>,
    statement: &'static str,
    build: impl FnOnce(&mut QueryBuilder<MySql>),
) -> Result<Vec<i64>, sqlx::Error> {
    let mut builder = QueryBuilder::new(statement);
    build(&mut builder);
    builder
        .build_query_scalar::<i64>()
        .fetch_all(&mut **tx)
        .await
}

/// `column IN (…)`.
fn push_in(builder: &mut QueryBuilder<MySql>, column: &'static str, values: &[i64]) {
    builder.push(column).push(" IN ");
    push_values(builder, values);
}

/// `(?, ?, …)` — the value tuple of an `IN`.
///
/// An empty slice means "the empty set", which matches nothing; MySQL rejects the literal
/// `IN ()` with a syntax error, so it becomes `IN (NULL)`. Prefer guarding the call site, but a
/// guard that is one `if` away from being forgotten must not take the whole sweep down with it —
/// this exact shape (`chapters` without any `comments`) failed a real run.
fn push_values(builder: &mut QueryBuilder<MySql>, values: &[i64]) {
    builder.push("(");
    if values.is_empty() {
        builder.push("NULL");
    } else {
        let mut separated = builder.separated(", ");
        for value in values {
            separated.push_bind(*value);
        }
    }
    builder.push(")");
}

/// `column LIKE ? ESCAPE '\\'`.
fn push_like(builder: &mut QueryBuilder<MySql>, column: &'static str, pattern: &str) {
    builder
        .push(column)
        .push(" LIKE ")
        .push_bind(pattern.to_owned())
        .push(" ESCAPE '\\\\'");
}

/// Add a count into the map (several statements can contribute to one table).
fn add(counts: &mut BTreeMap<String, i64>, table: &str, rows: u64) {
    *counts.entry(table.to_owned()).or_insert(0) += rows as i64;
}

/// The `NOT EXISTS` predicate that finds a case row whose target is gone.
///
/// `(target_type, target_id)` cannot be a foreign key (the target is one of three tables), so a
/// bulk `DELETE` can leave a case row behind. This is the one place that notices.
const ORPHAN_SQL: &str = "NOT EXISTS (SELECT 1 FROM `stories` s \
     WHERE c.target_type = 'story' AND s.id = c.target_id) \
     AND NOT EXISTS (SELECT 1 FROM `chapters` ch \
     WHERE c.target_type = 'chapter' AND ch.id = c.target_id) \
     AND NOT EXISTS (SELECT 1 FROM `reports` r \
     WHERE c.target_type = 'report' AND r.id = c.target_id)";

/// Run the sweep inside one transaction; rolls back when `dry_run`.
pub async fn purge_e2e_data(
    pool: &MySqlPool,
    options: &PurgeOptions<'_>,
    dry_run: bool,
) -> Result<BTreeMap<String, i64>, sqlx::Error> {
    let escaped = like_prefix(options.prefix);
    let slug = slug_prefix(options.prefix);
    let mut tx = pool.begin().await?;
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();

    // ── The id sets every statement keys off ────────────────────────────────
    let user_ids = if options.target_ids.is_empty() {
        let kept: Vec<&String> = options
            .keep_emails
            .iter()
            .filter(|address| !address.is_empty())
            .collect();
        select_ids(&mut tx, "SELECT id FROM `users` WHERE ", |builder| {
            push_like(builder, "email", &escaped);
            if !kept.is_empty() {
                builder.push(" AND email NOT IN (");
                {
                    let mut separated = builder.separated(", ");
                    for address in &kept {
                        separated.push_bind((*address).clone());
                    }
                }
                builder.push(")");
            }
        })
        .await?
    } else {
        select_ids(&mut tx, "SELECT id FROM `users` WHERE ", |builder| {
            push_in(builder, "id", &options.target_ids)
        })
        .await?
    };

    let story_ids = select_ids(&mut tx, "SELECT id FROM `stories` WHERE ", |builder| {
        push_like(builder, "title", &escaped);
        if !user_ids.is_empty() {
            builder.push(" OR ");
            push_in(builder, "author_id", &user_ids);
        }
    })
    .await?;

    let chapter_ids = if story_ids.is_empty() {
        Vec::new()
    } else {
        select_ids(&mut tx, "SELECT id FROM `chapters` WHERE ", |builder| {
            push_in(builder, "story_id", &story_ids)
        })
        .await?
    };

    let comment_ids = select_ids(&mut tx, "SELECT id FROM `comments` WHERE ", |builder| {
        let mut started = false;
        if !user_ids.is_empty() {
            push_in(builder, "author_id", &user_ids);
            started = true;
        }
        if !story_ids.is_empty() {
            if started {
                builder.push(" OR ");
            }
            push_in(builder, "story_id", &story_ids);
            started = true;
        }
        if !chapter_ids.is_empty() {
            if started {
                builder.push(" OR ");
            }
            push_in(builder, "chapter_id", &chapter_ids);
            started = true;
        }
        if !started {
            // No fixture account and no fixture story: nothing can match.
            builder.push("1 = 0");
        }
    })
    .await?;

    // ── 1. Rows that point at a chapter ─────────────────────────────────────
    if !user_ids.is_empty() || !chapter_ids.is_empty() {
        let rows = delete(&mut tx, "DELETE FROM `chapter_unlocks` WHERE ", |builder| {
            let mut started = false;
            if !user_ids.is_empty() {
                push_in(builder, "user_id", &user_ids);
                started = true;
            }
            if !chapter_ids.is_empty() {
                if started {
                    builder.push(" OR ");
                }
                push_in(builder, "chapter_id", &chapter_ids);
            }
        })
        .await?;
        add(&mut counts, "chapter_unlocks", rows);
    }

    if !chapter_ids.is_empty() {
        let rows = delete(
            &mut tx,
            "DELETE FROM `chapter_autosaves` WHERE ",
            |builder| push_in(builder, "chapter_id", &chapter_ids),
        )
        .await?;
        add(&mut counts, "chapter_autosaves", rows);

        // Replies first: `comments.parent_id` is RESTRICT and MySQL checks it per row, so a
        // parent cannot go while a child still names it — even inside one DELETE. Chapters with
        // no comments at all are normal, so the loop only runs when there is a set to delete.
        if !comment_ids.is_empty() {
            for _depth in 0..5 {
                let rows = delete(&mut tx, "DELETE FROM `comments` WHERE ", |builder| {
                    push_in(builder, "parent_id", &comment_ids)
                })
                .await?;
                if rows == 0 {
                    break;
                }
            }
        }
    }

    if !comment_ids.is_empty() {
        let rows = delete(&mut tx, "DELETE FROM `comments` WHERE ", |builder| {
            push_in(builder, "id", &comment_ids)
        })
        .await?;
        add(&mut counts, "comments", rows);
    }

    if !user_ids.is_empty() || !story_ids.is_empty() || !chapter_ids.is_empty() {
        let rows = delete(
            &mut tx,
            "DELETE FROM `reading_progress` WHERE ",
            |builder| {
                let mut started = false;
                if !user_ids.is_empty() {
                    push_in(builder, "user_id", &user_ids);
                    started = true;
                }
                if !story_ids.is_empty() {
                    if started {
                        builder.push(" OR ");
                    }
                    push_in(builder, "story_id", &story_ids);
                    started = true;
                }
                if !chapter_ids.is_empty() {
                    if started {
                        builder.push(" OR ");
                    }
                    push_in(builder, "chapter_id", &chapter_ids);
                }
            },
        )
        .await?;
        add(&mut counts, "reading_progress", rows);
    }

    if !chapter_ids.is_empty() {
        let rows = delete(&mut tx, "DELETE FROM `reports` WHERE ", |builder| {
            builder.push("kind = 'error' AND ");
            push_in(builder, "target_id", &chapter_ids);
        })
        .await?;
        add(&mut counts, "reports", rows);

        // Chapters last among the chapter-dependent rows: `comments`, `reading_progress`,
        // `chapter_unlocks`, `chapter_autosaves` and an error report all name a chapter with a
        // RESTRICT key, so a single one left behind fails the whole sweep (found by a real run).
        let rows = delete(&mut tx, "DELETE FROM `chapters` WHERE ", |builder| {
            push_in(builder, "story_id", &story_ids)
        })
        .await?;
        add(&mut counts, "chapters", rows);
    }

    // ── 2. Rows that point at a user ────────────────────────────────────────
    if !user_ids.is_empty() {
        let rows = delete(&mut tx, "DELETE FROM `tips` WHERE ", |builder| {
            push_in(builder, "from_user_id", &user_ids);
            builder.push(" OR ");
            push_in(builder, "to_user_id", &user_ids);
        })
        .await?;
        add(&mut counts, "tips", rows);

        let rows = delete(&mut tx, "DELETE FROM `payout_requests` WHERE ", |builder| {
            push_in(builder, "user_id", &user_ids);
            builder.push(" OR ");
            push_in(builder, "processed_by_id", &user_ids);
        })
        .await?;
        add(&mut counts, "payout_requests", rows);

        let rows = delete(&mut tx, "DELETE FROM `author_earnings` WHERE ", |builder| {
            push_in(builder, "user_id", &user_ids)
        })
        .await?;
        add(&mut counts, "author_earnings", rows);

        let rows = delete(&mut tx, "DELETE FROM `user_wallets` WHERE ", |builder| {
            push_in(builder, "user_id", &user_ids)
        })
        .await?;
        add(&mut counts, "user_wallets", rows);

        let rows = delete(
            &mut tx,
            "DELETE FROM `coin_transactions` WHERE ",
            |builder| push_in(builder, "user_id", &user_ids),
        )
        .await?;
        add(&mut counts, "coin_transactions", rows);

        // Admin decisions on fixture orders are audited under the bootstrap admin (who is kept),
        // so remove those entries by target instead of by actor.
        let order_ids = select_ids(&mut tx, "SELECT id FROM `orders` WHERE ", |builder| {
            push_in(builder, "user_id", &user_ids)
        })
        .await?;
        if !order_ids.is_empty() {
            let rows = delete(&mut tx, "DELETE FROM `audit_log` WHERE ", |builder| {
                builder.push("target_type = 'order' AND ");
                push_in(builder, "target_id", &order_ids);
            })
            .await?;
            add(&mut counts, "audit_log", rows);
        }

        let rows = delete(&mut tx, "DELETE FROM `orders` WHERE ", |builder| {
            push_in(builder, "user_id", &user_ids)
        })
        .await?;
        add(&mut counts, "orders", rows);

        let rows = delete(
            &mut tx,
            "DELETE FROM `user_subscriptions` WHERE ",
            |builder| push_in(builder, "user_id", &user_ids),
        )
        .await?;
        add(&mut counts, "user_subscriptions", rows);
    }

    // Crypto webhooks carry a fixture delivery id, so their replay-protection rows are
    // identifiable even though they do not point at a user.
    let rows = delete(&mut tx, "DELETE FROM `webhook_events` WHERE ", |builder| {
        push_like(builder, "event_id", &escaped)
    })
    .await?;
    add(&mut counts, "webhook_events", rows);

    if !user_ids.is_empty() {
        // One branch per kind: the OR is outside, so the kind has to be inside each condition. A
        // report resolved by a fixture account is found through `moderation_cases`, which owns
        // `resolved_by_id` since ADR-047.
        let resolved_report_ids = select_ids(
            &mut tx,
            "SELECT target_id FROM `moderation_cases` WHERE ",
            |builder| {
                builder.push("target_type = 'report' AND ");
                push_in(builder, "resolved_by_id", &user_ids);
            },
        )
        .await?;

        let rows = delete(&mut tx, "DELETE FROM `reports` WHERE ", |builder| {
            builder.push("(kind = 'content' AND ");
            push_in(builder, "reporter_id", &user_ids);
            builder.push(") OR (kind = 'copyright' AND ");
            push_in(builder, "reporter_id", &user_ids);
            builder.push(") OR (kind = 'error' AND ");
            push_in(builder, "reporter_id", &user_ids);
            builder.push(")");
            if !story_ids.is_empty() {
                // Any kind, not just `error`: an anonymous copyright notice (F-96) names no
                // reporter, so `story_id` is the only way to find it — and the foreign key
                // `reports_ibfk_4` refuses to let the story go while it is still there.
                builder.push(" OR ");
                push_in(builder, "story_id", &story_ids);
            }
            if !resolved_report_ids.is_empty() {
                builder.push(" OR ");
                push_in(builder, "id", &resolved_report_ids);
            }
        })
        .await?;
        add(&mut counts, "reports", rows);

        let rows = delete(&mut tx, "DELETE FROM `notifications` WHERE ", |builder| {
            push_in(builder, "user_id", &user_ids);
            builder.push(" OR ");
            push_in(builder, "actor_id", &user_ids);
        })
        .await?;
        add(&mut counts, "notifications", rows);
    }

    if !user_ids.is_empty() || !story_ids.is_empty() {
        let rows = delete(&mut tx, "DELETE FROM `story_likes` WHERE ", |builder| {
            let mut started = false;
            if !user_ids.is_empty() {
                push_in(builder, "user_id", &user_ids);
                started = true;
            }
            if !story_ids.is_empty() {
                if started {
                    builder.push(" OR ");
                }
                push_in(builder, "story_id", &story_ids);
            }
        })
        .await?;
        add(&mut counts, "story_likes", rows);

        let rows = delete(&mut tx, "DELETE FROM `story_favorites` WHERE ", |builder| {
            let mut started = false;
            if !user_ids.is_empty() {
                push_in(builder, "user_id", &user_ids);
                started = true;
            }
            if !story_ids.is_empty() {
                if started {
                    builder.push(" OR ");
                }
                push_in(builder, "story_id", &story_ids);
            }
        })
        .await?;
        add(&mut counts, "story_favorites", rows);
    }

    if !user_ids.is_empty() {
        let rows = delete(&mut tx, "DELETE FROM `author_follows` WHERE ", |builder| {
            push_in(builder, "follower_id", &user_ids);
            builder.push(" OR ");
            push_in(builder, "following_id", &user_ids);
        })
        .await?;
        add(&mut counts, "author_follows", rows);

        let rows = delete(&mut tx, "DELETE FROM `user_blocklist` WHERE ", |builder| {
            push_in(builder, "blocker_id", &user_ids);
            builder.push(" OR ");
            push_in(builder, "blocked_id", &user_ids);
        })
        .await?;
        add(&mut counts, "user_blocklist", rows);

        let rows = delete(&mut tx, "DELETE FROM `audit_log` WHERE ", |builder| {
            push_in(builder, "actor_id", &user_ids)
        })
        .await?;
        add(&mut counts, "audit_log", rows);
    }

    // ── 2b. The automation layer ────────────────────────────────────────────
    let service_account_ids = select_ids(
        &mut tx,
        "SELECT id FROM `service_accounts` WHERE ",
        |builder| push_like(builder, "name", &escaped),
    )
    .await?;

    for (table, statement, actor_column) in [
        (
            "moderation_notes",
            "DELETE FROM `moderation_notes` WHERE ",
            "author_user_id",
        ),
        (
            "moderation_reviews",
            "DELETE FROM `moderation_reviews` WHERE ",
            "actor_user_id",
        ),
    ] {
        if story_ids.is_empty() && service_account_ids.is_empty() && user_ids.is_empty() {
            continue;
        }
        let rows = delete(&mut tx, statement, |builder| {
            let mut started = false;
            if !story_ids.is_empty() {
                builder.push("(target_type = 'story' AND ");
                push_in(builder, "target_id", &story_ids);
                builder.push(")");
                started = true;
            }
            if !service_account_ids.is_empty() {
                if started {
                    builder.push(" OR ");
                }
                push_in(builder, "service_account_id", &service_account_ids);
                started = true;
            }
            if !user_ids.is_empty() {
                if started {
                    builder.push(" OR ");
                }
                push_in(builder, actor_column, &user_ids);
            }
        })
        .await?;
        add(&mut counts, table, rows);
    }

    // ── Outbox ──────────────────────────────────────────────────────────────
    //
    // Scoped first, always: an event whose payload names a purged story or account was queued by
    // the fixture that created it, so removing it is safe on a **shared** database — which is what
    // the local stack is now (ADR-105), with a real outbox that belongs to the operator.
    if !user_ids.is_empty() || !story_ids.is_empty() {
        let rows = delete(&mut tx, "DELETE FROM `outbound_events` WHERE ", |builder| {
            let mut started = false;
            for (path, values) in [
                ("$.data.story_id", story_ids.as_slice()),
                ("$.data.user_id", user_ids.as_slice()),
                ("$.data.author_id", user_ids.as_slice()),
            ] {
                if values.is_empty() {
                    continue;
                }
                if started {
                    builder.push(" OR ");
                }
                started = true;
                builder.push("CAST(JSON_EXTRACT(payload, ");
                builder.push_bind(path.to_owned());
                builder.push(") AS SIGNED) IN ");
                push_values(builder, values);
            }
            // No id set at all: match nothing rather than everything.
            if !started {
                builder.push("1 = 0");
            }
        })
        .await?;
        add(&mut counts, "outbound_events", rows);
    }

    // The blunt sweep, only where every queued event is a fixture by definition: the isolated test
    // stack. On a shared stack this flag would erase the operator's own pending deliveries.
    if options.include_outbox {
        let rows = delete(&mut tx, "DELETE FROM `outbound_events` WHERE ", |builder| {
            builder.push("1 = 1");
        })
        .await?;
        add(&mut counts, "outbound_events", rows);
    }

    if !service_account_ids.is_empty() {
        let rows = delete(&mut tx, "DELETE FROM `audit_log` WHERE ", |builder| {
            push_in(builder, "service_account_id", &service_account_ids)
        })
        .await?;
        add(&mut counts, "audit_log", rows);

        let rows = delete(&mut tx, "DELETE FROM `service_keys` WHERE ", |builder| {
            push_in(builder, "service_account_id", &service_account_ids)
        })
        .await?;
        add(&mut counts, "service_keys", rows);

        let rows = delete(
            &mut tx,
            "DELETE FROM `service_accounts` WHERE ",
            |builder| push_in(builder, "id", &service_account_ids),
        )
        .await?;
        add(&mut counts, "service_accounts", rows);
    }

    // ── 3. The stories themselves ───────────────────────────────────────────
    if !story_ids.is_empty() {
        let rows = delete(
            &mut tx,
            "DELETE FROM `story_categories` WHERE ",
            |builder| push_in(builder, "story_id", &story_ids),
        )
        .await?;
        add(&mut counts, "story_categories", rows);

        let rows = delete(&mut tx, "DELETE FROM `story_tags` WHERE ", |builder| {
            push_in(builder, "story_id", &story_ids)
        })
        .await?;
        add(&mut counts, "story_tags", rows);

        let rows = delete(&mut tx, "DELETE FROM `stories` WHERE ", |builder| {
            push_in(builder, "id", &story_ids)
        })
        .await?;
        add(&mut counts, "stories", rows);
    }

    // ── 4. Fixture reference data written through the admin API ─────────────
    // Orders and subscriptions naming a fixture plan go first: those keys are RESTRICT.
    let plan_ids = select_ids(
        &mut tx,
        "SELECT id FROM `subscription_plans` WHERE ",
        |builder| push_like(builder, "name", &escaped),
    )
    .await?;
    if !plan_ids.is_empty() {
        let rows = delete(&mut tx, "DELETE FROM `orders` WHERE ", |builder| {
            push_in(builder, "plan_id", &plan_ids)
        })
        .await?;
        add(&mut counts, "orders", rows);

        let rows = delete(
            &mut tx,
            "DELETE FROM `user_subscriptions` WHERE ",
            |builder| push_in(builder, "plan_id", &plan_ids),
        )
        .await?;
        add(&mut counts, "user_subscriptions", rows);

        let rows = delete(
            &mut tx,
            "DELETE FROM `subscription_plans` WHERE ",
            |builder| push_in(builder, "id", &plan_ids),
        )
        .await?;
        add(&mut counts, "subscription_plans", rows);
    }

    let rows = delete(&mut tx, "DELETE FROM `categories` WHERE ", |builder| {
        push_like(builder, "slug", &slug)
    })
    .await?;
    add(&mut counts, "categories", rows);

    let rows = delete(&mut tx, "DELETE FROM `tags` WHERE ", |builder| {
        push_like(builder, "slug", &slug)
    })
    .await?;
    add(&mut counts, "tags", rows);

    let rows = delete(&mut tx, "DELETE FROM `ad_campaigns` WHERE ", |builder| {
        push_like(builder, "title", &escaped)
    })
    .await?;
    add(&mut counts, "ad_campaigns", rows);

    let rows = delete(&mut tx, "DELETE FROM `ad_placements` WHERE ", |builder| {
        push_like(builder, "name", &escaped)
    })
    .await?;
    add(&mut counts, "ad_placements", rows);

    let rows = delete(&mut tx, "DELETE FROM `banned_terms` WHERE ", |builder| {
        push_like(builder, "term", &escaped)
    })
    .await?;
    add(&mut counts, "banned_terms", rows);

    // ── 5. Case rows whose target just went ────────────────────────────────
    let rows = delete(
        &mut tx,
        "DELETE c FROM `moderation_cases` c WHERE ",
        |builder| {
            builder.push(ORPHAN_SQL);
        },
    )
    .await?;
    add(&mut counts, "moderation_cases", rows);

    // ── 6. The accounts last: a sanction may name an actor about to disappear ─
    if !user_ids.is_empty() {
        let mut builder: QueryBuilder<MySql> =
            QueryBuilder::new("UPDATE `users` SET banned_by_id = NULL WHERE ");
        push_in(&mut builder, "banned_by_id", &user_ids);
        builder.build().execute(&mut *tx).await?;

        let rows = delete(&mut tx, "DELETE FROM `users` WHERE ", |builder| {
            push_in(builder, "id", &user_ids)
        })
        .await?;
        add(&mut counts, "users", rows);
    }

    if dry_run {
        tx.rollback().await?;
    } else {
        tx.commit().await?;
    }
    Ok(counts)
}

/// The three tables that own a case, with the name `moderation_cases` stores for them.
const CASE_SOURCES: [(&str, &str); 3] = [
    ("story", "stories"),
    ("chapter", "chapters"),
    ("report", "reports"),
];

/// How wrong the case table is: `"{kind}:missing"` per source plus `orphaned`.
///
/// `(target_type, target_id)` cannot be a foreign key, so a bulk `DELETE` or a database cascade can
/// leave a case row behind, and a manual `INSERT` can leave a target without one. This is the
/// answer to "and if it is already wrong?" — `kuytu-admin verify-moderation-cases`.
pub async fn case_drift(pool: &MySqlPool) -> Result<BTreeMap<String, i64>, sqlx::Error> {
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    for (target_type, table) in CASE_SOURCES {
        let statement: &'static str = match table {
            "stories" => {
                "SELECT COUNT(*) FROM `stories` s LEFT JOIN `moderation_cases` c \
                 ON c.target_type = 'story' AND c.target_id = s.id WHERE c.id IS NULL"
            }
            "chapters" => {
                "SELECT COUNT(*) FROM `chapters` s LEFT JOIN `moderation_cases` c \
                 ON c.target_type = 'chapter' AND c.target_id = s.id WHERE c.id IS NULL"
            }
            _ => {
                "SELECT COUNT(*) FROM `reports` s LEFT JOIN `moderation_cases` c \
                 ON c.target_type = 'report' AND c.target_id = s.id WHERE c.id IS NULL"
            }
        };
        let count: i64 = sqlx::query_scalar(statement).fetch_one(pool).await?;
        counts.insert(format!("{target_type}:missing"), count);
    }

    let orphaned: i64 = sqlx::query_scalar(concat!(
        "SELECT COUNT(*) FROM `moderation_cases` c WHERE ",
        "NOT EXISTS (SELECT 1 FROM `stories` s WHERE c.target_type = 'story' AND s.id = c.target_id) ",
        "AND NOT EXISTS (SELECT 1 FROM `chapters` ch \
         WHERE c.target_type = 'chapter' AND ch.id = c.target_id) ",
        "AND NOT EXISTS (SELECT 1 FROM `reports` r \
         WHERE c.target_type = 'report' AND r.id = c.target_id)"
    ))
    .fetch_one(pool)
    .await?;
    counts.insert("orphaned".to_owned(), orphaned);
    Ok(counts)
}

/// Make the case table consistent: drop orphans, re-create a default row for a missing case.
///
/// A missing row cannot be *recovered* — the state it held is exactly what is absent — so it is
/// re-created with the column defaults. This is a last resort for rows written outside the
/// application, not a routine operation.
pub async fn repair_cases(pool: &MySqlPool) -> Result<BTreeMap<String, i64>, sqlx::Error> {
    let mut changed: BTreeMap<String, i64> = BTreeMap::new();
    let mut tx = pool.begin().await?;

    let orphaned = delete(
        &mut tx,
        "DELETE c FROM `moderation_cases` c WHERE ",
        |builder| {
            builder.push(ORPHAN_SQL);
        },
    )
    .await?;
    changed.insert("orphaned".to_owned(), orphaned as i64);

    for (target_type, _) in CASE_SOURCES {
        // The three statements differ only in the source table, and sqlx 0.9 wants a literal, so
        // each one is written out.
        let statement: &'static str = match target_type {
            "story" => {
                "INSERT INTO `moderation_cases` \
                 (target_type, target_id, ai_status, priority, created_at, updated_at) \
                 SELECT 'story', s.id, 'unreviewed', 'normal', ?, ? FROM `stories` s \
                 LEFT JOIN `moderation_cases` c \
                 ON c.target_type = 'story' AND c.target_id = s.id WHERE c.id IS NULL"
            }
            "chapter" => {
                "INSERT INTO `moderation_cases` \
                 (target_type, target_id, ai_status, priority, created_at, updated_at) \
                 SELECT 'chapter', s.id, 'unreviewed', 'normal', ?, ? FROM `chapters` s \
                 LEFT JOIN `moderation_cases` c \
                 ON c.target_type = 'chapter' AND c.target_id = s.id WHERE c.id IS NULL"
            }
            _ => {
                "INSERT INTO `moderation_cases` \
                 (target_type, target_id, ai_status, priority, created_at, updated_at) \
                 SELECT 'report', s.id, 'unreviewed', 'normal', ?, ? FROM `reports` s \
                 LEFT JOIN `moderation_cases` c \
                 ON c.target_type = 'report' AND c.target_id = s.id WHERE c.id IS NULL"
            }
        };
        let now = chrono::Utc::now().naive_utc();
        let inserted = sqlx::query(statement)
            .bind(now)
            .bind(now)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        changed.insert(format!("{target_type}:missing"), inserted as i64);
    }

    tx.commit().await?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_is_escaped_before_it_reaches_like() {
        // Underscores and percent signs are wildcards; an unescaped `e2e_` would match `e2eX`.
        assert_eq!(like_prefix("e2e_"), "e2e\\_%");
        assert_eq!(like_prefix("100%"), "100\\%%");
        assert_eq!(like_prefix("back\\slash"), "back\\\\slash%");
    }

    #[test]
    fn a_slug_marker_uses_dashes() {
        assert_eq!(slug_prefix("e2e_"), "e2e-%");
    }

    #[test]
    fn an_empty_id_set_never_renders_in_brackets() {
        // MySQL answers `IN ()` with a syntax error, and one unguarded call site is enough to make
        // the whole sweep fail: chapters without comments produced exactly that (found by a real
        // run of `purge-e2e-data`).
        let mut builder = QueryBuilder::<MySql>::new("DELETE FROM `comments` WHERE ");
        push_in(&mut builder, "parent_id", &[]);
        assert_eq!(
            builder.sql(),
            "DELETE FROM `comments` WHERE parent_id IN (NULL)"
        );

        let mut builder = QueryBuilder::<MySql>::new("DELETE FROM `comments` WHERE ");
        push_in(&mut builder, "parent_id", &[3, 4]);
        assert_eq!(
            builder.sql(),
            "DELETE FROM `comments` WHERE parent_id IN (?, ?)"
        );
    }

    #[test]
    fn the_default_sweep_keeps_nothing_and_skips_the_outbox() {
        let options = PurgeOptions::new(DEFAULT_PREFIX);
        assert_eq!(options.prefix, "e2e_");
        assert!(options.keep_emails.is_empty());
        assert!(options.target_ids.is_empty());
        assert!(!options.include_outbox);
    }
}
