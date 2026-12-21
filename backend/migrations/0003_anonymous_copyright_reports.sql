-- F-96 / ADR-081 — a copyright complaint must be filable without an account.
--
-- A DMCA notice is not a product action: a rightsholder who has never signed up has to be able to
-- send one, and the safe-harbour process expects the platform to accept it. Until now
-- `reports.reporter_id` was `NOT NULL` with a foreign key to `users`, so the only way in was to
-- create an account — which is exactly the barrier the complaint route exists to avoid.
--
-- The column becomes nullable, and a CHECK keeps the exception to the one kind that needs it:
-- content and error reports stay tied to an account, because they are reader actions and the
-- moderator needs somebody to answer.
--
-- The foreign key stays. MySQL does not check a NULL against a foreign key, and a non-null value is
-- still guaranteed to name a real account.

ALTER TABLE `reports` MODIFY COLUMN `reporter_id` bigint NULL;

ALTER TABLE `reports`
  ADD CONSTRAINT `ck_reports_reporter_anonymous`
  CHECK (`reporter_id` IS NOT NULL OR `kind` = 'copyright');
