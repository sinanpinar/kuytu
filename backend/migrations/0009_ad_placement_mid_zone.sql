-- ADR-135: a band can step down through three fixed vendor sizes instead of two.
--
-- The brief asked for a footer band that is 900 px wide when the column allows it, 728 px when it
-- does not and 300 px on a phone. The vendor serves the size it is asked for, so those are three
-- separate zones, not one scaled creative (ADR-133). `zone_id` already carries the 900 and
-- `zone_id_mobile` the 300; this column carries the middle 728 step.
--
-- The account already owns all three: 900x250 `6118354`, 728x90 `6118336`, 300x250 `6118326`. A
-- placement without a middle box leaves this column NULL and behaves exactly as before.

ALTER TABLE `ad_placements`
  ADD COLUMN `zone_id_mid` varchar(64) DEFAULT NULL AFTER `zone_id_mobile`;

-- `footer` is the 900 → 728 → 300 band. `home_hero`/`list_bottom`/`reader_end` already serve the
-- 728x90 zone as their wide box, so they need no middle step.
UPDATE `ad_placements`
  SET `zone_id_mid` = '6118336'
  WHERE `location` = 'footer';
