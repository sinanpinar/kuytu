-- ADR-136: the public catalogue can sort by readership and by likes, not only by length.
--
-- `popular` was and stays `word_count DESC` (the UI calls it "Longest first"). The new `most_read`
-- and `most_liked` orders need a number the schema did not carry. Likes and favourites already live
-- in `story_likes` / `story_favorites`, so those are counted from the relation tables — one source
-- of truth: account deletion and the e2e purge delete those rows, and a denormalised copy would
-- drift there. Reads have no row anywhere, so the story carries the counter.
--
-- `int` (signed) like `word_count`, not `INT UNSIGNED`: sqlx refuses to decode an unsigned column
-- into `i64`, and two billion reads is beyond any catalogue this product can have.
--
-- Existing rows start at `0`: the history was never recorded, and inventing it from
-- `reading_progress` would count signed-in readers only.

ALTER TABLE `stories`
  ADD COLUMN `view_count` int NOT NULL DEFAULT '0' AFTER `word_count`;

-- The listing filters on `status = 'published'` and orders on `view_count DESC`; one composite
-- index serves both halves of that read.
CREATE INDEX `idx_stories_status_view_count` ON `stories` (`status`, `view_count`);
