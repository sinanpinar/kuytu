-- Seed the single AI-generation settings row (ADR-074).
--
-- `0001` created the table but no row. The Python application created id = 1 on first read, so
-- every database it ever served had the row and nothing noticed; the Rust reader uses
-- `SELECT ... WHERE id = 1` with `fetch_one` and correctly treats a miss as a failure, which made
-- a *fresh* install answer 500 on `GET /ai-stories/config` and left the admin PATCH with nothing
-- to update.
--
-- Seeding beats create-on-read: the PATCH endpoint is an UPDATE, and an UPDATE against zero rows
-- would report success while changing nothing. The values are the Python model's defaults, which
-- the operator's live row already matched field for field.
--
-- `INSERT IGNORE` keeps this re-runnable on a database that already has the row (every existing
-- deployment), and never overwrites an operator's configuration.

INSERT IGNORE INTO `ai_generation_settings`
  (`id`, `enabled`, `test_mode`, `min_chapters`, `max_chapters`, `default_chapters`,
   `max_categories`, `max_tags`, `max_active_jobs_per_user`, `daily_job_limit`,
   `max_top_up_attempts`, `job_timeout_minutes`, `test_max_chars_per_chapter`, `auto_submit`,
   `updated_by_id`)
VALUES
  (1, 1, 0, 1, 30, 5, 3, 10, 1, 5, 2, 30, 100, 1, NULL);
