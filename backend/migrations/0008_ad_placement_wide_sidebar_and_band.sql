-- ADR-133 (continued): the two zones the brief named exist at the vendor's nearest published sizes.
--
-- Measured against the vendor's own validation (2026-12-03), three ad types and five attempts:
--
--   Banner (2)         160x600, 300x250, 300x500, 728x90, 900x250  — **300x600 is refused**
--   Sticky Banner (17) 160x600, 300x250, 728x90, 900x250          — **320x50 is refused**
--   Mobile Banner (10) 300x100, 300x250, 300x50                   — **320x50 is refused**
--
-- So the intent is served by the closest published box, and the difference is stated rather than
-- hidden: a 300×600 skyscraper becomes **300×500** (`6119808`), and a 320×50 band becomes the
-- **300×50** mobile banner (`6119810`). Both were created on site 1122562 in the same vendor
-- category as every other zone, with Responsive Display Ads on, and neither touches a CPM floor,
-- capping or a blocked category.
--
-- The "sticky" part of the mobile band is ours, not the vendor's: the Sticky Banner ad type only
-- publishes 160x600/300x250/728x90/900x250, so a pinned band is a fixed wrapper around a mobile
-- banner — which is also what gives it a dismiss button and a once-per-session rule.

UPDATE `ad_placements`
  SET `provider` = 'exoclick', `zone_id` = '6119808', `zone_id_mobile` = '6118326'
  WHERE `location` = 'story_sidebar';

-- The band is mobile-only, so the same 300×50 zone answers both boxes.
UPDATE `ad_placements`
  SET `provider` = 'exoclick', `zone_id` = '6119810', `zone_id_mobile` = '6119810'
  WHERE `location` = 'reader_sticky';
