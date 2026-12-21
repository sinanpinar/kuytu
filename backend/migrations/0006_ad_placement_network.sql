-- ADR-129: the ad network belongs to the slot, and an operator edits it in the panel.
--
-- Before this, the network lived in the environment as `ADS_SLOT_<PLACEMENT>="<provider>:<param>"`
-- (ADR-126). That was right when the content security policy imported the vendor's hostnames — a
-- document request could not afford a database read on that path — but ADR-126 also removed the
-- vendor from the policy, so the only thing the request path still needs is "is any slot
-- configured", which the environment keeps as one flag.
--
-- The three columns below are what an operator actually changes: which network fills a slot, and
-- its zone id for a wide viewport and for a narrow one. Two zone columns rather than one because
-- the vendor publishes fixed sizes and a 728x90 cannot fit a 360 px screen; the component picks by
-- `matchMedia`, never by hiding a frame with CSS (a concealed frame still loads and still counts as
-- an impression).
--
-- `provider` is nullable on purpose: NULL means "this slot shows no network ad", which is the state
-- every slot ships in. An unknown value is refused by the resolver, so a typo fails closed rather
-- than framing something arbitrary.

ALTER TABLE `ad_placements`
  ADD COLUMN `provider` varchar(32) DEFAULT NULL AFTER `location`,
  ADD COLUMN `zone_id` varchar(64) DEFAULT NULL AFTER `provider`,
  ADD COLUMN `zone_id_mobile` varchar(64) DEFAULT NULL AFTER `zone_id`;
