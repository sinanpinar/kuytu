-- ADR-111 — record that a payment arrived after its invoice had already expired.
--
-- `/admin/orders?payment_flag=late` is part of the frozen contract (`reference/api.md`), and it was
-- dead: the route parsed no `payment_flag` at all, so every value answered the unfiltered list with
-- a `200`. Three of the five flags could be derived from columns the webhook already writes
-- (`provider_status = 'partial' | 'overpaid'`, `requires_review`, `manual_refund_required`);
-- **`late` could not**, because the only moment it is knowable is the transition itself: the
-- provider expires the invoice, and later a payment settles it. `mark_paid` overwrites `status` and
-- `provider_status` in the same statement, so after it runs nothing on the row remembers that the
-- order had expired.
--
-- So the fact is captured where it happens and stored here. A boolean, not a timestamp: the
-- operator's question is "did this arrive late", and `paid_at` already carries the clock. `status`
-- remains the source of truth for where the order is; this column only widens what `payment_flag`
-- can answer, and `IF(status = 'expired', 1, late_payment)` in `mark_paid` is the single writer, so
-- the manual, mock and crypto paths cannot drift.
--
-- Existing rows default to `0` on purpose: the history that would prove a past late payment was
-- never recorded, and inventing it from `webhook_events` payloads would be a guess. The flag starts
-- being true from the first settlement that follows this migration.

ALTER TABLE `orders`
  ADD COLUMN `late_payment` tinyint(1) NOT NULL DEFAULT '0' AFTER `manual_refund_required`;
