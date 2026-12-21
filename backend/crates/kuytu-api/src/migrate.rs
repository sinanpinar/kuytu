//! Schema ownership after the cutover (ADR-069).
//!
//! Until wave W10 the Python application owned the schema with Alembic. The Rust API now applies
//! `backend/migrations/` through `sqlx::migrate!`, which embeds the SQL in the binary — a
//! deployment therefore cannot run a migration file that is newer than its image, and the
//! `_sqlx_migrations` table records exactly what was applied.
//!
//! The retry is the behaviour the Python `docker-entrypoint.sh` had: MySQL may still be starting
//! when the container comes up, and ten attempts three seconds apart is what the compose health
//! dependency needed. Exhausting them stops the process instead of serving on an unknown schema.

use std::time::Duration;

use sqlx::MySqlPool;
use sqlx::migrate::{MigrateError, Migrator};

/// The embedded migration set. `../../migrations` is `backend/migrations/` from this crate.
pub static MIGRATIONS: Migrator = sqlx::migrate!("../../migrations");

/// How many times a failing migration is retried before the process gives up.
pub const MAX_ATTEMPTS: u32 = 10;

/// Delay between two migration attempts.
pub const RETRY_DELAY: Duration = Duration::from_secs(3);

/// Apply every pending migration once.
pub async fn run(pool: &MySqlPool) -> Result<(), MigrateError> {
    MIGRATIONS.run(pool).await
}

/// Apply the pending migrations, retrying a transient failure the way the Python entrypoint did.
pub async fn run_with_retry(pool: &MySqlPool) -> anyhow::Result<()> {
    let mut attempt: u32 = 1;
    loop {
        match run(pool).await {
            Ok(()) => {
                tracing::info!(
                    migrations = MIGRATIONS.iter().count(),
                    "schema is up to date"
                );
                return Ok(());
            }
            Err(error) if attempt >= MAX_ATTEMPTS => {
                anyhow::bail!("schema migration failed after {attempt} attempts: {error}");
            }
            Err(error) => {
                tracing::warn!(
                    %error,
                    attempt,
                    "schema migration failed; retrying in {}s",
                    RETRY_DELAY.as_secs()
                );
                attempt += 1;
                tokio::time::sleep(RETRY_DELAY).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_set_holds_the_verified_history() {
        let migrations: Vec<_> = MIGRATIONS.iter().collect();
        assert_eq!(
            migrations.len(),
            10,
            "the squashed baseline, the AI settings seed, the anonymous-notice migration, the \
             late-payment column, the outbox claim, the ad-network columns, the page placements, \
             the wide sidebar + mobile band, the ad-placement mid zone and the story view counter"
        );
        assert_eq!(migrations[0].version, 1);
        // sqlx stores the description with the filename's underscores turned into spaces.
        assert_eq!(migrations[0].description, "baseline 2026 11 08");
        assert_eq!(migrations[1].version, 2);
        assert_eq!(migrations[1].description, "seed ai generation settings");
        assert_eq!(migrations[2].version, 3);
        assert_eq!(migrations[2].description, "anonymous copyright reports");
        assert_eq!(migrations[3].version, 4);
        assert_eq!(migrations[3].description, "order late payment");
        assert_eq!(migrations[4].version, 5);
        assert_eq!(migrations[4].description, "outbox processing");
        assert_eq!(migrations[5].version, 6);
        assert_eq!(migrations[5].description, "ad placement network");
        assert_eq!(migrations[6].version, 7);
        assert_eq!(migrations[6].description, "ad placement page slots");
        assert_eq!(migrations[7].version, 8);
        assert_eq!(
            migrations[7].description,
            "ad placement wide sidebar and band"
        );
        assert_eq!(migrations[8].version, 9);
        assert_eq!(migrations[8].description, "ad placement mid zone");
        assert_eq!(migrations[9].version, 10);
        assert_eq!(migrations[9].description, "story view count");
    }

    #[test]
    fn the_second_migration_seeds_the_ai_settings_row() {
        // `0001` creates `ai_generation_settings` but no row; the reader treats a miss as a
        // failure and the admin PATCH is an UPDATE, so a fresh install needs the row (ADR-074).
        let sql = MIGRATIONS
            .iter()
            .nth(1)
            .expect("the seed migration")
            .sql
            .as_ref();
        assert!(sql.contains("INSERT IGNORE INTO `ai_generation_settings`"));
        assert!(
            !sql.contains("ON DUPLICATE KEY UPDATE"),
            "a seed must never overwrite an operator's configuration"
        );
    }

    #[test]
    fn the_baseline_creates_the_whole_schema_and_seeds_the_reference_data() {
        let sql = MIGRATIONS.iter().next().expect("baseline").sql.as_ref();
        // 40 tables and 21 CHECK constraints, measured against the Alembic chain (ADR-069).
        assert_eq!(sql.matches("CREATE TABLE").count(), 40);
        assert_eq!(sql.matches("CONSTRAINT `ck_").count(), 21);
        assert!(
            !sql.lines().any(|line| line
                .trim_start()
                .to_ascii_uppercase()
                .starts_with("DROP TABLE")),
            "a migration must not be able to destroy data"
        );
        assert!(!sql.contains("CREATE TABLE `alembic_version`"));

        // The reference rows the Alembic chain seeded are part of the baseline, because an empty
        // taxonomy leaves the product unusable (ADR-069).
        for table in [
            "ad_placements",
            "ai_story_generation_prices",
            "categories",
            "subscription_plans",
            "tags",
        ] {
            assert!(
                sql.contains(&format!("INSERT INTO `{table}`")),
                "the baseline must seed `{table}`"
            );
        }
        // A user row would mean a baked-in credential; the first admin comes from the CLI.
        assert!(!sql.contains("INSERT INTO `users`"));
        assert!(!sql.contains("INSERT INTO `settings`"));
    }
}
