-- ADR-133: page placements carry the zones the operator already owns.
--
-- The eight page placements are new rows; the operator's existing zones are reused rather than new
-- ones created, because "too many ad zones for the site's content" is a documented rejection reason
-- at the vendor. Two sizes exist in the account (728x90 `6118336`, 300x250 `6116966`) plus one
-- 300x250 mobile banner (`6118326`), and every placement below is one of those three.
--
-- `home_infeed` and `list_infeed` are intentionally left without a provider: their format is the
-- vendor's native recommendation widget, which is script-based and would widen `script-src` beyond
-- the frame-only allowance the policy keeps on purpose (ADR-124/125/126). They stay unconfigured —
-- and the client registry keeps them `enabled: false` — until that work is done, so neither renders
-- an empty box.
--
-- `reader_sticky` is left unconfigured for the same kind of reason: the vendor publishes 300x50, not
-- the 320x50 band the brief asked for. The placement exists, is switched off, and is one panel edit
-- away once a zone of the right size exists.

INSERT IGNORE INTO `ad_placements` (`name`, `description`, `location`, `is_active`, `created_at`, `updated_at`) VALUES
  ('home_hero',        'Home: the band under the hero',              'home_hero',        1, UTC_TIMESTAMP(), UTC_TIMESTAMP()),
  ('home_infeed',      'Home: in the newest-stories grid',           'home_infeed',      1, UTC_TIMESTAMP(), UTC_TIMESTAMP()),
  ('list_infeed',      'List surfaces: in the card grid',            'list_infeed',      1, UTC_TIMESTAMP(), UTC_TIMESTAMP()),
  ('list_bottom',      'List surfaces: above the pagination',        'list_bottom',      1, UTC_TIMESTAMP(), UTC_TIMESTAMP()),
  ('story_sidebar',    'Story detail: the sticky rail',              'story_sidebar',    1, UTC_TIMESTAMP(), UTC_TIMESTAMP()),
  ('reader_inarticle', 'Chapter reader: inside the prose',           'reader_inarticle', 1, UTC_TIMESTAMP(), UTC_TIMESTAMP()),
  ('reader_end',       'Chapter reader: before the chapter navigation','reader_end',     1, UTC_TIMESTAMP(), UTC_TIMESTAMP()),
  ('reader_sticky',    'Chapter reader: the mobile sticky band',     'reader_sticky',    1, UTC_TIMESTAMP(), UTC_TIMESTAMP());

-- The leaderboards: 728x90 on a wide screen, the 300x250 mobile banner on a phone.
UPDATE `ad_placements` SET `provider` = 'exoclick', `zone_id` = '6118336', `zone_id_mobile` = '6118326'
  WHERE `location` IN ('home_hero', 'list_bottom', 'reader_end');

-- The in-article unit and the rail: 300x250 in both viewports, one zone, one box.
UPDATE `ad_placements` SET `provider` = 'exoclick', `zone_id` = '6116966', `zone_id_mobile` = '6118326'
  WHERE `location` IN ('story_sidebar', 'reader_inarticle');
