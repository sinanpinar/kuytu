"""The status vocabularies are enforced by the database, not only by the services (ADR-050).

Before `008` a typo was a writable row: `status='puplished'` went in silently and the story simply
vanished from every query that filters on `published`. These tests exist because the constraint is
easy to lose — any future squash that regenerates from the models drops a `CHECK` the models do not
declare (ADR-042) — so the contract is asserted from the outside: the constraint is there, and a bad
value is refused.
"""

from __future__ import annotations

from typing import Any

import pytest
from sqlalchemy import text
from sqlalchemy.exc import DBAPIError

# The full list, written out rather than imported from the migration: a revision whose name starts
# with a digit is not an importable module, and a test that read the same tuple it asserts would
# prove nothing. Adding a constraint means adding it here too — which is the point.
EXPECTED_CHECKS: frozenset[tuple[str, str]] = frozenset(
    {
        ("stories", "ck_stories_status"),
        ("chapters", "ck_chapters_status"),
        ("reports", "ck_reports_kind"),
        ("reports", "ck_reports_status"),
        ("reports", "ck_reports_report_type"),
        ("moderation_cases", "ck_cases_target_type"),
        ("moderation_cases", "ck_cases_ai_status"),
        ("moderation_cases", "ck_cases_priority"),
        ("moderation_reviews", "ck_reviews_target_type"),
        ("moderation_reviews", "ck_reviews_priority"),
        ("moderation_notes", "ck_notes_target_type"),
        ("moderation_notes", "ck_notes_kind"),
        ("orders", "ck_orders_status"),
        ("orders", "ck_orders_type"),
        ("user_subscriptions", "ck_subscriptions_status"),
        ("webhook_events", "ck_webhooks_status"),
        ("outbound_events", "ck_outbox_status"),
        ("ai_story_jobs", "ck_ai_jobs_status"),
        ("author_earnings", "ck_earnings_status"),
        ("payout_requests", "ck_payouts_status"),
    }
)


def test_every_expected_check_constraint_exists(db: Any) -> None:
    """A missing constraint is a silent regression, so the names are listed, not sampled."""
    db.rollback()
    rows = db.execute(
        text(
            "SELECT table_name, constraint_name FROM information_schema.table_constraints "
            "WHERE table_schema = DATABASE() AND constraint_type = 'CHECK'"
        )
    ).all()
    present = {(str(table), str(name)) for table, name in rows}
    missing = sorted(EXPECTED_CHECKS - present)
    assert not missing, f"missing CHECK constraints: {missing}"



def test_a_misspelled_story_status_is_refused(db: Any) -> None:
    """`puplished` was writable before `008`. The savepoint keeps the failure out of the fixture."""
    db.rollback()
    with pytest.raises(DBAPIError):
        savepoint = db.begin_nested()
        try:
            db.execute(
                text(
                    "INSERT INTO stories (author_id, title, status) "
                    "VALUES (1, 'e2e_ck_probe', 'puplished')"
                )
            )
        finally:
            savepoint.rollback()
    db.rollback()


def test_a_report_status_from_another_kind_is_refused(db: Any) -> None:
    """The composite rule: `takedown` is a copyright status and meaningless for an error report."""
    db.rollback()
    with pytest.raises(DBAPIError):
        savepoint = db.begin_nested()
        try:
            db.execute(
                text(
                    "INSERT INTO reports (kind, reporter_id, target_type, target_id, status) "
                    "VALUES ('error', 1, 'chapter', 1, 'takedown')"
                )
            )
        finally:
            savepoint.rollback()
    db.rollback()
