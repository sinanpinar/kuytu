-- =============================================================================
-- Kuytu schema baseline (ADR-069)
--
-- This is the whole schema in one migration. It was produced from the Alembic chain
-- `001_baseline_2026_11_08` -> `010_smtp_integration` (the history the Python application
-- applied) by running `alembic upgrade head` against an empty MySQL 8 and dumping the result
-- with `mysqldump --no-data`. Nothing was hand-written: 40 tables, 21 CHECK constraints.
--
-- Deliberate differences from the dump:
--   * no `DROP TABLE` statements - a migration must never be able to destroy data, so an
--     accidental re-run fails loudly on `table already exists` instead of wiping the database;
--   * no `alembic_version` table - `_sqlx_migrations` is the new history;
--   * tables are topologically ordered by their foreign keys, so `FOREIGN_KEY_CHECKS=0` is
--     not needed and a typo in a REFERENCES clause cannot pass unnoticed.
--
-- The nine Python revisions are archived in `backend/migrations/_alembic_history/versions/`
-- (moved there when the Python application was removed, ADR-069); they are history and are never
-- edited.
-- =============================================================================

CREATE TABLE `ad_placements` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `name` varchar(50) NOT NULL,
  `description` varchar(255) DEFAULT NULL,
  `location` varchar(30) NOT NULL,
  `is_active` tinyint(1) NOT NULL DEFAULT '1',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_ad_placements_name` (`name`),
  KEY `idx_ad_placements_location` (`location`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `banned_terms` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `term` varchar(255) NOT NULL,
  `is_regex` tinyint(1) NOT NULL DEFAULT '0',
  `created_by_id` bigint DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `categories` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `name` varchar(100) NOT NULL,
  `slug` varchar(120) NOT NULL,
  `description` text,
  `parent_id` bigint DEFAULT NULL,
  `is_active` tinyint(1) NOT NULL DEFAULT '1',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `ix_categories_slug` (`slug`),
  KEY `parent_id` (`parent_id`),
  CONSTRAINT `categories_ibfk_1` FOREIGN KEY (`parent_id`) REFERENCES `categories` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `outbound_events` (
  `id` varchar(36) NOT NULL,
  `type` varchar(64) NOT NULL,
  `payload` json NOT NULL,
  `status` varchar(16) NOT NULL DEFAULT 'pending',
  `attempts` int NOT NULL DEFAULT '0',
  `next_attempt_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `last_error` varchar(1000) DEFAULT NULL,
  `dedupe_key` varchar(191) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `delivered_at` datetime DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dedupe_key` (`dedupe_key`),
  KEY `idx_outbound_events_due` (`status`,`next_attempt_at`),
  KEY `idx_outbound_events_type` (`type`,`created_at`),
  CONSTRAINT `ck_outbox_status` CHECK ((`status` in (_utf8mb4'pending',_utf8mb4'delivered',_utf8mb4'failed',_utf8mb4'dead')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `service_accounts` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `name` varchar(64) NOT NULL,
  `scopes` json NOT NULL,
  `is_active` tinyint(1) NOT NULL DEFAULT '1',
  `description` varchar(255) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `name` (`name`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `service_keys` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `service_account_id` bigint NOT NULL,
  `key_prefix` varchar(16) NOT NULL,
  `key_hash` varchar(64) NOT NULL,
  `label` varchar(64) DEFAULT NULL,
  `expires_at` datetime DEFAULT NULL,
  `revoked_at` datetime DEFAULT NULL,
  `last_used_at` datetime DEFAULT NULL,
  `last_used_ip` varchar(45) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `key_prefix` (`key_prefix`),
  KEY `idx_service_keys_account` (`service_account_id`,`revoked_at`),
  CONSTRAINT `service_keys_ibfk_1` FOREIGN KEY (`service_account_id`) REFERENCES `service_accounts` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `subscription_plans` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `name` varchar(100) NOT NULL,
  `description` text,
  `price` int NOT NULL DEFAULT '0',
  `duration_days` int NOT NULL DEFAULT '30',
  `benefits` json DEFAULT NULL,
  `is_active` tinyint(1) NOT NULL DEFAULT '1',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_subscription_plans_name` (`name`),
  KEY `idx_subscription_plans_active` (`is_active`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `tags` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `name` varchar(50) NOT NULL,
  `slug` varchar(60) NOT NULL,
  `is_active` tinyint(1) NOT NULL DEFAULT '1',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `ix_tags_slug` (`slug`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `users` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `username` varchar(50) NOT NULL,
  `email` varchar(255) NOT NULL,
  `password_hash` varchar(255) NOT NULL,
  `display_name` varchar(100) DEFAULT NULL,
  `biography` text,
  `role` enum('user','author','moderator','admin') NOT NULL DEFAULT 'user',
  `accept_terms_at` datetime DEFAULT NULL,
  `terms_version` varchar(20) DEFAULT NULL,
  `email_verified_at` datetime DEFAULT NULL,
  `is_active` tinyint(1) NOT NULL DEFAULT '1',
  `is_shadow_banned` tinyint(1) NOT NULL DEFAULT '0',
  `suspended_until` datetime DEFAULT NULL,
  `banned_at` datetime DEFAULT NULL,
  `ban_reason` text,
  `banned_by_id` bigint DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `deleted_at` datetime DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `ix_users_email` (`email`),
  UNIQUE KEY `ix_users_username` (`username`),
  KEY `idx_users_suspended_until` (`suspended_until`),
  KEY `ix_users_role` (`role`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `webhook_events` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `provider` varchar(30) NOT NULL,
  `event_id` varchar(120) NOT NULL,
  `event_type` varchar(50) DEFAULT NULL,
  `status` varchar(20) NOT NULL DEFAULT 'processing',
  `payload` json DEFAULT NULL,
  `error_message` text,
  `processed_at` datetime DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_webhook_events_provider_event` (`provider`,`event_id`),
  KEY `idx_webhook_events_status` (`status`),
  KEY `idx_webhook_events_type` (`event_type`),
  CONSTRAINT `ck_webhooks_status` CHECK ((`status` in (_utf8mb4'processing',_utf8mb4'processed',_utf8mb4'failed',_utf8mb4'ignored')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `ad_campaigns` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `title` varchar(150) NOT NULL,
  `placement_id` bigint NOT NULL,
  `target_url` varchar(500) NOT NULL,
  `text_html` text NOT NULL,
  `impression_limit` int NOT NULL DEFAULT '0',
  `click_limit` int NOT NULL DEFAULT '0',
  `impressions_count` int NOT NULL DEFAULT '0',
  `clicks_count` int NOT NULL DEFAULT '0',
  `starts_at` datetime DEFAULT NULL,
  `ends_at` datetime DEFAULT NULL,
  `is_active` tinyint(1) NOT NULL DEFAULT '1',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `idx_ad_campaigns_placement_active` (`placement_id`,`is_active`),
  CONSTRAINT `ad_campaigns_ibfk_1` FOREIGN KEY (`placement_id`) REFERENCES `ad_placements` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `ai_generation_settings` (
  `id` int NOT NULL AUTO_INCREMENT,
  `enabled` tinyint(1) NOT NULL,
  `test_mode` tinyint(1) NOT NULL,
  `min_chapters` int NOT NULL,
  `max_chapters` int NOT NULL,
  `default_chapters` int NOT NULL,
  `max_categories` int NOT NULL,
  `max_tags` int NOT NULL,
  `max_active_jobs_per_user` int NOT NULL,
  `daily_job_limit` int NOT NULL,
  `max_top_up_attempts` int NOT NULL,
  `job_timeout_minutes` int NOT NULL,
  `test_max_chars_per_chapter` int NOT NULL,
  `auto_submit` tinyint(1) NOT NULL,
  `updated_by_id` bigint DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `updated_by_id` (`updated_by_id`),
  CONSTRAINT `ai_generation_settings_ibfk_1` FOREIGN KEY (`updated_by_id`) REFERENCES `users` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `ai_story_generation_prices` (
  `id` int NOT NULL AUTO_INCREMENT,
  `word_count` int NOT NULL,
  `coins_per_chapter` int NOT NULL,
  `is_active` tinyint(1) NOT NULL,
  `updated_by_id` bigint DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `word_count` (`word_count`),
  KEY `updated_by_id` (`updated_by_id`),
  CONSTRAINT `ai_story_generation_prices_ibfk_1` FOREIGN KEY (`updated_by_id`) REFERENCES `users` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `audit_log` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `actor_id` bigint DEFAULT NULL,
  `service_account_id` bigint DEFAULT NULL,
  `action` varchar(50) NOT NULL,
  `target_type` varchar(50) NOT NULL,
  `target_id` bigint NOT NULL,
  `details` json DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `idx_audit_log_created` (`created_at`),
  KEY `idx_audit_log_service_account` (`service_account_id`),
  KEY `idx_audit_log_target` (`target_type`,`target_id`),
  KEY `ix_audit_log_actor_id` (`actor_id`),
  CONSTRAINT `audit_log_ibfk_1` FOREIGN KEY (`actor_id`) REFERENCES `users` (`id`),
  CONSTRAINT `audit_log_ibfk_2` FOREIGN KEY (`service_account_id`) REFERENCES `service_accounts` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `author_earnings` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `user_id` bigint NOT NULL,
  `amount` int NOT NULL,
  `source` varchar(30) NOT NULL,
  `source_id` bigint NOT NULL,
  `status` varchar(20) NOT NULL DEFAULT 'pending',
  `available_at` datetime DEFAULT NULL,
  `paid_out_coins` int NOT NULL DEFAULT '0',
  `paid_out_at` datetime DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `idx_author_earnings_source` (`source`,`source_id`),
  KEY `idx_author_earnings_status_available` (`status`,`available_at`),
  KEY `idx_author_earnings_user_status` (`user_id`,`status`),
  CONSTRAINT `author_earnings_ibfk_1` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`),
  CONSTRAINT `ck_earnings_status` CHECK ((`status` in (_utf8mb4'pending',_utf8mb4'available',_utf8mb4'paid_out')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `author_follows` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `follower_id` bigint NOT NULL,
  `following_id` bigint NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_author_follows` (`follower_id`,`following_id`),
  KEY `idx_follows_follower` (`follower_id`),
  KEY `idx_follows_following` (`following_id`),
  CONSTRAINT `author_follows_ibfk_1` FOREIGN KEY (`follower_id`) REFERENCES `users` (`id`),
  CONSTRAINT `author_follows_ibfk_2` FOREIGN KEY (`following_id`) REFERENCES `users` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `coin_transactions` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `user_id` bigint NOT NULL,
  `amount` int NOT NULL,
  `balance_after` int NOT NULL,
  `type` varchar(30) NOT NULL,
  `reference_type` varchar(30) DEFAULT NULL,
  `reference_id` bigint DEFAULT NULL,
  `idempotency_key` varchar(120) NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_coin_transactions_idempotency_key` (`idempotency_key`),
  KEY `idx_coin_transactions_reference` (`reference_type`,`reference_id`),
  KEY `idx_coin_transactions_user` (`user_id`),
  KEY `idx_coin_transactions_user_created` (`user_id`,`created_at`),
  CONSTRAINT `coin_transactions_ibfk_1` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `moderation_cases` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `target_type` varchar(16) NOT NULL,
  `target_id` bigint NOT NULL,
  `ai_status` varchar(20) NOT NULL DEFAULT 'unreviewed',
  `priority` varchar(8) NOT NULL DEFAULT 'normal',
  `assigned_to_id` bigint DEFAULT NULL,
  `resolved_by_id` bigint DEFAULT NULL,
  `resolved_at` datetime DEFAULT NULL,
  `ai_human_agreed` tinyint(1) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_moderation_cases_target` (`target_type`,`target_id`),
  KEY `idx_moderation_cases_queue` (`target_type`,`ai_status`,`priority`),
  KEY `ix_moderation_cases_assigned_to_id` (`assigned_to_id`),
  KEY `ix_moderation_cases_resolved_by_id` (`resolved_by_id`),
  CONSTRAINT `moderation_cases_ibfk_1` FOREIGN KEY (`assigned_to_id`) REFERENCES `users` (`id`),
  CONSTRAINT `moderation_cases_ibfk_2` FOREIGN KEY (`resolved_by_id`) REFERENCES `users` (`id`) ON DELETE SET NULL,
  CONSTRAINT `ck_cases_ai_status` CHECK ((`ai_status` in (_utf8mb4'unreviewed',_utf8mb4'auto_approved',_utf8mb4'auto_rejected',_utf8mb4'needs_human',_utf8mb4'error',_utf8mb4'human_resolved'))),
  CONSTRAINT `ck_cases_priority` CHECK ((`priority` in (_utf8mb4'normal',_utf8mb4'high'))),
  CONSTRAINT `ck_cases_target_type` CHECK ((`target_type` in (_utf8mb4'story',_utf8mb4'chapter',_utf8mb4'report')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `moderation_notes` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `target_type` varchar(16) NOT NULL,
  `target_id` bigint NOT NULL,
  `report_kind` varchar(16) DEFAULT NULL,
  `kind` varchar(20) NOT NULL DEFAULT 'note',
  `body` text NOT NULL,
  `author_user_id` bigint DEFAULT NULL,
  `service_account_id` bigint DEFAULT NULL,
  `created_at` datetime NOT NULL,
  PRIMARY KEY (`id`),
  KEY `author_user_id` (`author_user_id`),
  KEY `service_account_id` (`service_account_id`),
  KEY `idx_moderation_notes_kind` (`kind`,`created_at`),
  KEY `idx_moderation_notes_target` (`target_type`,`target_id`,`created_at`),
  CONSTRAINT `moderation_notes_ibfk_1` FOREIGN KEY (`author_user_id`) REFERENCES `users` (`id`),
  CONSTRAINT `moderation_notes_ibfk_2` FOREIGN KEY (`service_account_id`) REFERENCES `service_accounts` (`id`),
  CONSTRAINT `ck_notes_kind` CHECK ((`kind` in (_utf8mb4'note',_utf8mb4'sanction_proposal'))),
  CONSTRAINT `ck_notes_target_type` CHECK ((`target_type` in (_utf8mb4'story',_utf8mb4'chapter',_utf8mb4'report')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `moderation_reviews` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `target_type` varchar(16) NOT NULL,
  `target_id` bigint NOT NULL,
  `report_kind` varchar(16) DEFAULT NULL,
  `submission_revision` int DEFAULT NULL,
  `source` varchar(8) NOT NULL,
  `decision` varchar(16) NOT NULL,
  `automated` tinyint(1) NOT NULL DEFAULT '0',
  `priority` varchar(8) NOT NULL DEFAULT 'normal',
  `confidence` decimal(4,3) DEFAULT NULL,
  `summary` text,
  `reasons` json NOT NULL,
  `checks` json NOT NULL,
  `uncertainty_reason` text,
  `error_detail` text,
  `workflow_execution_id` varchar(128) DEFAULT NULL,
  `actor_user_id` bigint DEFAULT NULL,
  `service_account_id` bigint DEFAULT NULL,
  `dedupe_key` varchar(191) NOT NULL,
  `created_at` datetime NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dedupe_key` (`dedupe_key`),
  KEY `actor_user_id` (`actor_user_id`),
  KEY `service_account_id` (`service_account_id`),
  KEY `idx_moderation_reviews_created` (`created_at`),
  KEY `idx_moderation_reviews_target` (`target_type`,`target_id`,`created_at`),
  CONSTRAINT `moderation_reviews_ibfk_1` FOREIGN KEY (`actor_user_id`) REFERENCES `users` (`id`),
  CONSTRAINT `moderation_reviews_ibfk_2` FOREIGN KEY (`service_account_id`) REFERENCES `service_accounts` (`id`),
  CONSTRAINT `ck_reviews_priority` CHECK ((`priority` in (_utf8mb4'normal',_utf8mb4'high'))),
  CONSTRAINT `ck_reviews_target_type` CHECK ((`target_type` in (_utf8mb4'story',_utf8mb4'chapter',_utf8mb4'report')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `notifications` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `user_id` bigint NOT NULL,
  `type` varchar(50) NOT NULL,
  `actor_id` bigint DEFAULT NULL,
  `story_id` bigint DEFAULT NULL,
  `chapter_id` bigint DEFAULT NULL,
  `comment_id` bigint DEFAULT NULL,
  `payload` json DEFAULT NULL,
  `is_read` tinyint(1) NOT NULL DEFAULT '0',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `actor_id` (`actor_id`),
  KEY `idx_notifications_user` (`user_id`,`is_read`),
  KEY `idx_notifications_user_created` (`user_id`,`created_at`),
  CONSTRAINT `notifications_ibfk_1` FOREIGN KEY (`actor_id`) REFERENCES `users` (`id`),
  CONSTRAINT `notifications_ibfk_2` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `payout_requests` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `user_id` bigint NOT NULL,
  `amount` int NOT NULL,
  `status` varchar(20) NOT NULL DEFAULT 'pending',
  `payment_method` varchar(30) NOT NULL,
  `notes` text,
  `processed_by_id` bigint DEFAULT NULL,
  `processed_at` datetime DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `processed_by_id` (`processed_by_id`),
  KEY `idx_payout_requests_status` (`status`),
  KEY `idx_payout_requests_user_status` (`user_id`,`status`),
  CONSTRAINT `payout_requests_ibfk_1` FOREIGN KEY (`processed_by_id`) REFERENCES `users` (`id`),
  CONSTRAINT `payout_requests_ibfk_2` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`),
  CONSTRAINT `ck_payouts_status` CHECK ((`status` in (_utf8mb4'pending',_utf8mb4'approved',_utf8mb4'rejected',_utf8mb4'paid',_utf8mb4'failed')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `settings` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `setting_key` varchar(96) NOT NULL,
  `value` text NOT NULL,
  `is_secret` tinyint(1) NOT NULL,
  `updated_by` bigint DEFAULT NULL,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `service` varchar(32) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_setting_service_key` (`service`,`setting_key`),
  KEY `fk_app_settings_updated_by` (`updated_by`),
  KEY `idx_settings_service` (`service`),
  CONSTRAINT `fk_app_settings_updated_by` FOREIGN KEY (`updated_by`) REFERENCES `users` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `stories` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `author_id` bigint NOT NULL,
  `title` varchar(255) NOT NULL,
  `description` text,
  `cover_url` varchar(500) DEFAULT NULL,
  `status` varchar(20) NOT NULL,
  `word_count` int NOT NULL DEFAULT '0',
  `is_ai_generated` tinyint(1) NOT NULL DEFAULT '0',
  `author_declaration_at` datetime DEFAULT NULL,
  `submitted_at` datetime DEFAULT NULL,
  `published_at` datetime DEFAULT NULL,
  `rejected_at` datetime DEFAULT NULL,
  `reject_reason` text,
  `submission_revision` int NOT NULL DEFAULT '1',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `deleted_at` datetime DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `idx_stories_author` (`author_id`),
  KEY `idx_stories_status` (`status`),
  KEY `idx_stories_status_published` (`status`,`published_at`),
  KEY `idx_stories_status_submitted` (`status`,`submitted_at`),
  FULLTEXT KEY `idx_stories_fulltext` (`title`,`description`),
  CONSTRAINT `stories_ibfk_2` FOREIGN KEY (`author_id`) REFERENCES `users` (`id`),
  CONSTRAINT `ck_stories_status` CHECK ((`status` in (_utf8mb4'draft',_utf8mb4'pending_review',_utf8mb4'published',_utf8mb4'rejected',_utf8mb4'unpublished')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `story_categories` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `story_id` bigint NOT NULL,
  `category_id` bigint NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_story_categories_story_category` (`story_id`,`category_id`),
  KEY `idx_sc_category_story` (`category_id`,`story_id`),
  KEY `ix_story_categories_category_id` (`category_id`),
  KEY `ix_story_categories_story_id` (`story_id`),
  CONSTRAINT `story_categories_ibfk_1` FOREIGN KEY (`category_id`) REFERENCES `categories` (`id`),
  CONSTRAINT `story_categories_ibfk_2` FOREIGN KEY (`story_id`) REFERENCES `stories` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `story_favorites` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `story_id` bigint NOT NULL,
  `user_id` bigint NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_story_favorites` (`story_id`,`user_id`),
  KEY `idx_story_favorites_story` (`story_id`),
  KEY `idx_story_favorites_user` (`user_id`),
  CONSTRAINT `story_favorites_ibfk_1` FOREIGN KEY (`story_id`) REFERENCES `stories` (`id`),
  CONSTRAINT `story_favorites_ibfk_2` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `story_likes` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `story_id` bigint NOT NULL,
  `user_id` bigint NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_story_likes` (`story_id`,`user_id`),
  KEY `idx_story_likes_story` (`story_id`),
  KEY `idx_story_likes_user` (`user_id`),
  CONSTRAINT `story_likes_ibfk_1` FOREIGN KEY (`story_id`) REFERENCES `stories` (`id`),
  CONSTRAINT `story_likes_ibfk_2` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `story_tags` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `story_id` bigint NOT NULL,
  `tag_id` bigint NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_story_tags_story_tag` (`story_id`,`tag_id`),
  KEY `idx_st_tag_story` (`tag_id`,`story_id`),
  KEY `ix_story_tags_story_id` (`story_id`),
  KEY `ix_story_tags_tag_id` (`tag_id`),
  CONSTRAINT `story_tags_ibfk_1` FOREIGN KEY (`story_id`) REFERENCES `stories` (`id`),
  CONSTRAINT `story_tags_ibfk_2` FOREIGN KEY (`tag_id`) REFERENCES `tags` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `tips` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `from_user_id` bigint NOT NULL,
  `to_user_id` bigint NOT NULL,
  `amount` int NOT NULL,
  `platform_fee` int NOT NULL DEFAULT '0',
  `net_amount` int NOT NULL DEFAULT '0',
  `coin_transaction_id` bigint NOT NULL,
  `message` varchar(500) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `coin_transaction_id` (`coin_transaction_id`),
  KEY `idx_tips_from_user` (`from_user_id`),
  KEY `idx_tips_to_user` (`to_user_id`),
  KEY `idx_tips_to_user_created` (`to_user_id`,`created_at`),
  CONSTRAINT `tips_ibfk_1` FOREIGN KEY (`coin_transaction_id`) REFERENCES `coin_transactions` (`id`),
  CONSTRAINT `tips_ibfk_2` FOREIGN KEY (`from_user_id`) REFERENCES `users` (`id`),
  CONSTRAINT `tips_ibfk_3` FOREIGN KEY (`to_user_id`) REFERENCES `users` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `user_blocklist` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `blocker_id` bigint NOT NULL,
  `blocked_id` bigint NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_user_blocklist` (`blocker_id`,`blocked_id`),
  KEY `idx_blocklist_blocked` (`blocked_id`),
  KEY `idx_blocklist_blocker` (`blocker_id`),
  CONSTRAINT `user_blocklist_ibfk_1` FOREIGN KEY (`blocked_id`) REFERENCES `users` (`id`),
  CONSTRAINT `user_blocklist_ibfk_2` FOREIGN KEY (`blocker_id`) REFERENCES `users` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `user_subscriptions` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `user_id` bigint NOT NULL,
  `plan_id` bigint NOT NULL,
  `status` varchar(20) NOT NULL DEFAULT 'active',
  `current_period_start` datetime NOT NULL,
  `current_period_end` datetime NOT NULL,
  `cancel_at_period_end` tinyint(1) NOT NULL DEFAULT '0',
  `auto_renew` tinyint(1) NOT NULL DEFAULT '1',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `plan_id` (`plan_id`),
  KEY `idx_user_subscriptions_period_end` (`current_period_end`),
  KEY `idx_user_subscriptions_user_status` (`user_id`,`status`),
  CONSTRAINT `user_subscriptions_ibfk_1` FOREIGN KEY (`plan_id`) REFERENCES `subscription_plans` (`id`),
  CONSTRAINT `user_subscriptions_ibfk_2` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`),
  CONSTRAINT `ck_subscriptions_status` CHECK ((`status` in (_utf8mb4'active',_utf8mb4'cancelled',_utf8mb4'expired',_utf8mb4'past_due')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `user_wallets` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `user_id` bigint NOT NULL,
  `balance` int NOT NULL DEFAULT '0',
  `version` int NOT NULL DEFAULT '0',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_user_wallets_user` (`user_id`),
  CONSTRAINT `user_wallets_ibfk_1` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`),
  CONSTRAINT `ck_user_wallets_balance_non_negative` CHECK ((`balance` >= 0))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `ai_story_jobs` (
  `id` varchar(36) NOT NULL,
  `user_id` bigint NOT NULL,
  `parent_job_id` varchar(36) DEFAULT NULL,
  `attempt` int NOT NULL,
  `status` varchar(32) NOT NULL,
  `brief` json NOT NULL,
  `chapter_count` int NOT NULL,
  `words_per_chapter` int NOT NULL,
  `generated_chapters` int NOT NULL,
  `last_result_attempt` int DEFAULT NULL,
  `price_snapshot` json NOT NULL,
  `coin_cost` int NOT NULL,
  `refund_coins` int NOT NULL,
  `coin_transaction_id` bigint DEFAULT NULL,
  `refund_transaction_id` bigint DEFAULT NULL,
  `story_id` bigint DEFAULT NULL,
  `workflow_execution_id` varchar(128) DEFAULT NULL,
  `progress` int NOT NULL,
  `error_detail` text,
  `idempotency_key` varchar(120) NOT NULL,
  `is_test` tinyint(1) NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `started_at` datetime DEFAULT NULL,
  `completed_at` datetime DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `idempotency_key` (`idempotency_key`),
  KEY `coin_transaction_id` (`coin_transaction_id`),
  KEY `parent_job_id` (`parent_job_id`),
  KEY `refund_transaction_id` (`refund_transaction_id`),
  KEY `story_id` (`story_id`),
  KEY `ix_ai_story_jobs_created` (`created_at`),
  KEY `ix_ai_story_jobs_user_id` (`user_id`),
  KEY `ix_ai_story_jobs_user_status` (`user_id`,`status`),
  CONSTRAINT `ai_story_jobs_ibfk_1` FOREIGN KEY (`coin_transaction_id`) REFERENCES `coin_transactions` (`id`) ON DELETE SET NULL,
  CONSTRAINT `ai_story_jobs_ibfk_2` FOREIGN KEY (`parent_job_id`) REFERENCES `ai_story_jobs` (`id`) ON DELETE SET NULL,
  CONSTRAINT `ai_story_jobs_ibfk_3` FOREIGN KEY (`refund_transaction_id`) REFERENCES `coin_transactions` (`id`) ON DELETE SET NULL,
  CONSTRAINT `ai_story_jobs_ibfk_4` FOREIGN KEY (`story_id`) REFERENCES `stories` (`id`) ON DELETE SET NULL,
  CONSTRAINT `ai_story_jobs_ibfk_5` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`) ON DELETE CASCADE,
  CONSTRAINT `ck_ai_jobs_status` CHECK ((`status` in (_utf8mb4'queued',_utf8mb4'running',_utf8mb4'awaiting_top_up',_utf8mb4'completed',_utf8mb4'partially_completed',_utf8mb4'failed',_utf8mb4'cancelled',_utf8mb4'expired')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `chapters` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `story_id` bigint NOT NULL,
  `title` varchar(255) NOT NULL,
  `content` text NOT NULL,
  `content_warning` varchar(255) DEFAULT NULL,
  `ordering` int NOT NULL,
  `word_count` int NOT NULL DEFAULT '0',
  `status` varchar(20) NOT NULL,
  `is_free` tinyint(1) NOT NULL DEFAULT '1',
  `price_coins` int NOT NULL DEFAULT '0',
  `submitted_at` datetime DEFAULT NULL,
  `published_at` datetime DEFAULT NULL,
  `author_declaration_at` datetime DEFAULT NULL,
  `reject_reason` text,
  `rejected_at` datetime DEFAULT NULL,
  `submission_revision` int NOT NULL DEFAULT '1',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `deleted_at` datetime DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `idx_chapters_status` (`status`),
  KEY `idx_chapters_story` (`story_id`),
  KEY `idx_chapters_story_ordering` (`story_id`,`ordering`),
  CONSTRAINT `chapters_ibfk_3` FOREIGN KEY (`story_id`) REFERENCES `stories` (`id`),
  CONSTRAINT `ck_chapters_status` CHECK ((`status` in (_utf8mb4'draft',_utf8mb4'pending_review',_utf8mb4'published',_utf8mb4'rejected',_utf8mb4'unpublished')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `comments` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `story_id` bigint NOT NULL,
  `chapter_id` bigint NOT NULL,
  `author_id` bigint NOT NULL,
  `parent_id` bigint DEFAULT NULL,
  `content` text NOT NULL,
  `is_edited` tinyint(1) NOT NULL DEFAULT '0',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `deleted_at` datetime DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `story_id` (`story_id`),
  KEY `idx_comments_author` (`author_id`),
  KEY `idx_comments_chapter` (`chapter_id`),
  KEY `idx_comments_chapter_created` (`chapter_id`,`created_at`),
  KEY `idx_comments_parent` (`parent_id`),
  CONSTRAINT `comments_ibfk_1` FOREIGN KEY (`author_id`) REFERENCES `users` (`id`),
  CONSTRAINT `comments_ibfk_2` FOREIGN KEY (`chapter_id`) REFERENCES `chapters` (`id`),
  CONSTRAINT `comments_ibfk_3` FOREIGN KEY (`parent_id`) REFERENCES `comments` (`id`),
  CONSTRAINT `comments_ibfk_4` FOREIGN KEY (`story_id`) REFERENCES `stories` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `orders` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `user_id` bigint NOT NULL,
  `order_type` varchar(20) NOT NULL,
  `status` varchar(20) NOT NULL DEFAULT 'created',
  `amount` decimal(10,2) NOT NULL,
  `currency` varchar(3) NOT NULL DEFAULT 'TRY',
  `coins` int DEFAULT NULL,
  `plan_id` bigint DEFAULT NULL,
  `subscription_id` bigint DEFAULT NULL,
  `provider` varchar(30) NOT NULL,
  `provider_order_id` varchar(120) DEFAULT NULL,
  `provider_payment_id` varchar(120) DEFAULT NULL,
  `checkout_url` varchar(500) DEFAULT NULL,
  `idempotency_key` varchar(120) NOT NULL,
  `metadata` json DEFAULT NULL,
  `paid_at` datetime DEFAULT NULL,
  `provider_status` varchar(40) DEFAULT NULL,
  `payment_note` varchar(500) DEFAULT NULL,
  `paid_amount` decimal(24,8) DEFAULT NULL,
  `paid_currency` varchar(20) DEFAULT NULL,
  `requires_review` tinyint(1) NOT NULL DEFAULT '0',
  `manual_refund_required` tinyint(1) NOT NULL DEFAULT '0',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_orders_idempotency_key` (`idempotency_key`),
  UNIQUE KEY `uq_orders_provider_order_id` (`provider_order_id`),
  KEY `plan_id` (`plan_id`),
  KEY `subscription_id` (`subscription_id`),
  KEY `idx_orders_provider_status` (`provider_status`),
  KEY `idx_orders_review` (`requires_review`,`status`),
  KEY `idx_orders_type_status` (`order_type`,`status`),
  KEY `idx_orders_user_status` (`user_id`,`status`),
  CONSTRAINT `orders_ibfk_1` FOREIGN KEY (`plan_id`) REFERENCES `subscription_plans` (`id`),
  CONSTRAINT `orders_ibfk_2` FOREIGN KEY (`subscription_id`) REFERENCES `user_subscriptions` (`id`),
  CONSTRAINT `orders_ibfk_3` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`),
  CONSTRAINT `ck_orders_status` CHECK ((`status` in (_utf8mb4'created',_utf8mb4'pending',_utf8mb4'processing',_utf8mb4'paid',_utf8mb4'failed',_utf8mb4'expired',_utf8mb4'refunded',_utf8mb4'chargeback'))),
  CONSTRAINT `ck_orders_type` CHECK ((`order_type` in (_utf8mb4'coin_purchase',_utf8mb4'subscription')))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `reading_progress` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `user_id` bigint NOT NULL,
  `story_id` bigint NOT NULL,
  `chapter_id` bigint NOT NULL,
  `position` int NOT NULL DEFAULT '0',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_reading_progress` (`user_id`,`chapter_id`),
  KEY `chapter_id` (`chapter_id`),
  KEY `story_id` (`story_id`),
  KEY `idx_rp_user_story` (`user_id`,`story_id`),
  CONSTRAINT `reading_progress_ibfk_1` FOREIGN KEY (`chapter_id`) REFERENCES `chapters` (`id`),
  CONSTRAINT `reading_progress_ibfk_2` FOREIGN KEY (`story_id`) REFERENCES `stories` (`id`),
  CONSTRAINT `reading_progress_ibfk_3` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `reports` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `kind` varchar(16) NOT NULL,
  `reporter_id` bigint NOT NULL,
  `target_type` varchar(20) NOT NULL,
  `target_id` bigint NOT NULL,
  `story_id` bigint DEFAULT NULL,
  `status` varchar(20) NOT NULL DEFAULT 'open',
  `resolution_note` text,
  `policy_clause` varchar(50) DEFAULT NULL,
  `reason` text,
  `full_name` varchar(255) DEFAULT NULL,
  `contact_email` varchar(255) DEFAULT NULL,
  `copyright_work` text,
  `good_faith_statement` text,
  `signature` varchar(255) DEFAULT NULL,
  `report_type` varchar(20) DEFAULT NULL,
  `description` text,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `ix_reports_kind` (`kind`),
  KEY `ix_reports_reporter_id` (`reporter_id`),
  KEY `ix_reports_status` (`status`),
  KEY `ix_reports_story_id` (`story_id`),
  KEY `idx_reports_status` (`kind`,`status`,`created_at`),
  KEY `idx_reports_target` (`target_type`,`target_id`),
  CONSTRAINT `reports_ibfk_1` FOREIGN KEY (`reporter_id`) REFERENCES `users` (`id`),
  CONSTRAINT `reports_ibfk_4` FOREIGN KEY (`story_id`) REFERENCES `stories` (`id`),
  CONSTRAINT `ck_reports_kind` CHECK ((`kind` in (_utf8mb4'content',_utf8mb4'copyright',_utf8mb4'error'))),
  CONSTRAINT `ck_reports_report_type` CHECK ((`report_type` in (_utf8mb4'typo',_utf8mb4'formatting',_utf8mb4'technical'))),
  CONSTRAINT `ck_reports_status` CHECK ((((`kind` = _utf8mb4'content') and (`status` in (_utf8mb4'open',_utf8mb4'reviewing',_utf8mb4'resolved',_utf8mb4'dismissed'))) or ((`kind` = _utf8mb4'copyright') and (`status` in (_utf8mb4'open',_utf8mb4'reviewing',_utf8mb4'takedown',_utf8mb4'dismissed'))) or ((`kind` = _utf8mb4'error') and (`status` in (_utf8mb4'open',_utf8mb4'fixed',_utf8mb4'dismissed')))))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `chapter_autosaves` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `chapter_id` bigint NOT NULL,
  `content` text NOT NULL,
  `version` int NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  KEY `idx_autosaves_chapter` (`chapter_id`),
  CONSTRAINT `chapter_autosaves_ibfk_1` FOREIGN KEY (`chapter_id`) REFERENCES `chapters` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `chapter_unlocks` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `user_id` bigint NOT NULL,
  `chapter_id` bigint NOT NULL,
  `price_at_time` int NOT NULL DEFAULT '0',
  `coin_transaction_id` bigint NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_chapter_unlocks_user_chapter` (`user_id`,`chapter_id`),
  KEY `coin_transaction_id` (`coin_transaction_id`),
  KEY `idx_chapter_unlocks_chapter` (`chapter_id`),
  KEY `idx_chapter_unlocks_user` (`user_id`),
  CONSTRAINT `chapter_unlocks_ibfk_1` FOREIGN KEY (`chapter_id`) REFERENCES `chapters` (`id`),
  CONSTRAINT `chapter_unlocks_ibfk_2` FOREIGN KEY (`coin_transaction_id`) REFERENCES `coin_transactions` (`id`),
  CONSTRAINT `chapter_unlocks_ibfk_3` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- =============================================================================
-- Reference data (ADR-069)
--
-- The Alembic chain seeded these rows as part of `upgrade head`: 4 ad placements, the four price
-- tiers, 20 categories, 3 subscription plans and 60 tags. Without them a fresh database answers an
-- empty taxonomy and `GET /ads` has nothing to serve, so they are part of the baseline rather than
-- an operator step. `settings` and `users` are deliberately empty: the platform settings come from
-- the service defaults and the first admin comes from `kuytu-admin create-admin`.
-- =============================================================================

INSERT INTO `ad_placements` (`id`, `name`, `description`, `location`, `is_active`, `created_at`, `updated_at`) VALUES (1,'header','Page header','header',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(2,'sidebar','Sidebar','sidebar',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(3,'between_chapters','Between chapters','between_chapters',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(4,'footer','Page footer','footer',1,'2026-11-15 04:21:13','2026-11-15 04:21:13');
INSERT INTO `ai_story_generation_prices` (`id`, `word_count`, `coins_per_chapter`, `is_active`, `updated_by_id`, `created_at`, `updated_at`) VALUES (1,500,15,1,NULL,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(2,1000,25,1,NULL,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(3,1500,34,1,NULL,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(4,2000,40,1,NULL,'2026-11-15 04:21:13','2026-11-15 04:21:13');
INSERT INTO `categories` (`id`, `name`, `slug`, `description`, `parent_id`, `is_active`, `created_at`, `updated_at`) VALUES (77,'Fantasy','fantasy','Magic, imagined worlds and the stories that grow from them.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(78,'Science Fiction','science-fiction','Futures, technologies and the questions they raise.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(79,'Mystery','mystery','A puzzle at the centre and a reader trying to solve it.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(80,'Thriller','thriller','Tension, stakes and a story that will not let go.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(81,'Romance','romance','Two people finding their way towards each other.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(82,'Historical Fiction','historical-fiction','Stories set in the past, grounded in their own time.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(83,'Adventure','adventure','Journeys, risks and the road that keeps going.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(84,'Drama','drama','Conflict, choice and the ties that strain under both.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(85,'Horror','horror','Dread, the uncanny and what waits in the dark.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(86,'Crime','crime','Crime, its consequences and the people on either side.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(87,'Literary Fiction','literary-fiction','Character-led stories written for the language itself.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(88,'Humor','humor','Comic situations and stories told with a light touch.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(89,'Slice of Life','slice-of-life','Ordinary days, small moments and quiet change.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(90,'Fairy Tales','fairy-tales','Folklore, fables and stories retold for new readers.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(91,'Western','western','Frontier towns, long rides and old scores.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(92,'Coming of Age','coming-of-age','Growing up, first choices and the road to becoming.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(93,'Supernatural','supernatural','Ghosts, spirits and things beyond the everyday.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(94,'Dystopia','dystopia','Worlds under pressure and the people who push back.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(95,'Steampunk','steampunk','Brass, steam and invention out of its time.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(96,'Short Stories','short-stories','Complete stories told in a single sitting.',NULL,1,'2026-11-15 04:21:13','2026-11-15 04:21:13');
INSERT INTO `subscription_plans` (`id`, `name`, `description`, `price`, `duration_days`, `benefits`, `is_active`, `created_at`, `updated_at`) VALUES (47,'Monthly','30 days of ad-free reading',250,30,'{\"no_ads\": true}',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(48,'3 Months','90 days of ad-free reading',650,90,'{\"no_ads\": true, \"discount_percent\": 13}',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(49,'Yearly','365 days of ad-free reading',2000,365,'{\"no_ads\": true, \"discount_percent\": 33}',1,'2026-11-15 04:21:13','2026-11-15 04:21:13');
INSERT INTO `tags` (`id`, `name`, `slug`, `is_active`, `created_at`, `updated_at`) VALUES (117,'magic','magic',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(118,'dragons','dragons',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(119,'quest','quest',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(120,'prophecy','prophecy',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(121,'space opera','space-opera',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(122,'time travel','time-travel',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(123,'cyberpunk','cyberpunk',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(124,'detective','detective',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(125,'whodunit','whodunit',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(126,'cozy mystery','cozy-mystery',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(127,'espionage','espionage',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(128,'slow burn','slow-burn',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(129,'enemies to lovers','enemies-to-lovers',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(130,'found family','found-family',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(131,'friendship','friendship',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(132,'small town','small-town',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(133,'survival','survival',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(134,'heist','heist',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(135,'ghost story','ghost-story',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(136,'folklore','folklore',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(137,'mythology','mythology',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(138,'retelling','retelling',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(139,'post apocalyptic','post-apocalyptic',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(140,'artificial intelligence','artificial-intelligence',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(141,'first contact','first-contact',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(142,'parallel worlds','parallel-worlds',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(143,'diary','diary',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(144,'unreliable narrator','unreliable-narrator',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(145,'plot twist','plot-twist',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(146,'multiple pov','multiple-pov',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(147,'first person','first-person',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(148,'novella','novella',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(149,'series','series',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(150,'standalone','standalone',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(151,'hidden letter','hidden-letter',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(152,'lost heir','lost-heir',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(153,'rebellion','rebellion',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(154,'kingdom','kingdom',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(155,'castle','castle',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(156,'library','library',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(157,'bookstore','bookstore',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(158,'winter','winter',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(159,'summer','summer',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(160,'road trip','road-trip',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(161,'train','train',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(162,'island','island',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(163,'forest','forest',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(164,'mountain','mountain',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(165,'village','village',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(166,'city','city',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(167,'academy','academy',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(168,'mentor','mentor',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(169,'apprentice','apprentice',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(170,'family secret','family-secret',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(171,'old house','old-house',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(172,'storm','storm',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(173,'festival','festival',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(174,'inheritance','inheritance',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(175,'map','map',1,'2026-11-15 04:21:13','2026-11-15 04:21:13'),(176,'compass','compass',1,'2026-11-15 04:21:13','2026-11-15 04:21:13');
