-- ADR-121: a real claim needs a state that means "a dispatcher is holding this row".
--
-- `claim_due` selected with `FOR UPDATE SKIP LOCKED` and then committed without an `UPDATE`: the
-- lock died at the commit and the rows stayed `pending`, so two dispatchers delivered the same
-- event (measured: two `outbox_dead` rows and `attempts = 2` for one event, three runs out of
-- three). `processing` is that state; the row keeps the lease deadline in `next_attempt_at`, which
-- is why there is no new column.
ALTER TABLE `outbound_events`
  DROP CHECK `ck_outbox_status`;

ALTER TABLE `outbound_events`
  ADD CONSTRAINT `ck_outbox_status`
  CHECK (`status` IN ('pending', 'processing', 'delivered', 'failed', 'dead'));
