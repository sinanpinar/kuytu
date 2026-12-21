"""The review engine's case surface: claim/release, reopen, notes — the depth item 11 of ADR-108.

`service/review.rs` was the thinnest large file under the API suite (52.60 % after ADR-109). The
routes reached it, but three families never ran over HTTP:

* **claim / release** — a moderator takes a case and only that moderator can give it back;
* **reopen** — an automated decision goes back to the human queue, with a reason;
* **notes** — a note or a *sanction proposal* on a case, sanitised and listed.

Writing the specs exposed two defects that had never been reachable:

1. `add_note` validated `kind` against `note|proposal` while the contract, the database `CHECK`
   and the list filter all say `note|sanction_proposal`: a **sanction proposal could not be
   created** (422) and `proposal` reached the `CHECK` and answered 500. Fixed here.
2. `claim`/`release` did not check that the target exists — the case state is keyed by
   `(target_type, target_id)` with no foreign key, so `claim` on an unknown id inserted a
   `moderation_cases` row for a story that is not there. Fixed here (404, and a spec asserting no
   row was written).
"""

from __future__ import annotations

from collections.abc import Callable, Iterator
from typing import Any

import httpx
import pytest
from sqlalchemy import text

from support import (
    assert_error,
    create_chapter,
    create_story,
    make_moderator,
    register,
    request,
    submit_story,
    with_service_key,
)

REVIEW_PATH = "/api/v1/moderation/reviews"
MODE_PATH = "/api/v1/admin/automation/mode"
NOTES_PATH = "/api/v1/moderation/notes"


@pytest.fixture(autouse=True)
def restore_mode(db: Any) -> Iterator[None]:
    """Put `AUTOMATION_MODE` back exactly as it was (the same rule as `test_automation_mode`)."""
    before = db.execute(
        text("SELECT value FROM settings WHERE service = 'app' AND setting_key = 'AUTOMATION_MODE'")
    ).first()
    yield
    db.rollback()
    db.execute(
        text("DELETE FROM settings WHERE service = 'app' AND setting_key = 'AUTOMATION_MODE'")
    )
    if before is not None:
        db.execute(
            text(
                "INSERT INTO settings (service, setting_key, value, is_secret, updated_by,"
                " updated_at) VALUES ('app', 'AUTOMATION_MODE', :value, 0, NULL,"
                " UTC_TIMESTAMP())"
            ),
            {"value": before[0]},
        )
    db.commit()


def _submitted(client: httpx.Client, author: dict[str, Any]) -> dict[str, Any]:
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    return submit_story(client, author["token"], story["id"])


def _story(client: httpx.Client, token: str, story_id: int) -> dict[str, Any]:
    response = request(client, "GET", f"/api/v1/stories/{story_id}", token=token)
    assert response.status_code == 200, response.text
    return response.json()

# ── claim / release ───────────────────────────────────────────────────────


def test_a_moderator_claims_a_case_and_only_its_holder_can_release_it(
    client: httpx.Client,
    admin: dict[str, Any],
    author: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """One holder at a time: 409 for the second claimer, 403 for a foreign release."""
    story = _submitted(client, author)
    other = make_moderator(client, admin["token"], register(client, prefix="e2e_mod2"))
    claim_path = f"/api/v1/moderation/queue/{story['id']}/claim"
    release_path = f"/api/v1/moderation/queue/{story['id']}/release"

    claimed = request(client, "POST", claim_path, token=moderator["token"])
    assert claimed.status_code == 200, claimed.text
    body = claimed.json()
    assert body["assigned_to_id"] == moderator["id"]
    assert body["story_id"] == story["id"]

    # Claiming again is the same claim, not a conflict.
    again = request(client, "POST", claim_path, token=moderator["token"])
    assert again.status_code == 200, again.text
    assert again.json()["assigned_to_id"] == moderator["id"]

    # Somebody else may not take it, and the refusal names the holder.
    conflict = request(client, "POST", claim_path, token=other["token"])
    assert_error(conflict, 409, "CASE_ALREADY_CLAIMED")
    assert str(moderator["id"]) in conflict.json()["error"]["message"], conflict.text

    # Nor release it.
    foreign = request(client, "POST", release_path, token=other["token"])
    assert_error(foreign, 403, "FORBIDDEN")

    released = request(client, "POST", release_path, token=moderator["token"])
    assert released.status_code == 200, released.text
    assert released.json()["assigned_to_id"] is None

    # The case is free again.
    second_claim = request(client, "POST", claim_path, token=other["token"])
    assert second_claim.status_code == 200, second_claim.text
    assert second_claim.json()["assigned_to_id"] == other["id"]

    # The story reads the case state back to the author's view of the queue.
    assert _story(client, author["token"], story["id"])["assigned_to_id"] == other["id"]


def test_claim_and_release_a_chapter_reports_its_story(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])

    claimed = request(
        client, "POST", f"/api/v1/moderation/chapters/{chapter['id']}/claim", token=moderator["token"]
    )
    assert claimed.status_code == 200, claimed.text
    assert claimed.json()["story_id"] == story["id"]
    assert claimed.json()["assigned_to_id"] == moderator["id"]

    released = request(
        client,
        "POST",
        f"/api/v1/moderation/chapters/{chapter['id']}/release",
        token=moderator["token"],
    )
    assert released.status_code == 200, released.text
    assert released.json()["assigned_to_id"] is None


def test_claiming_an_unknown_target_is_a_404_and_writes_no_case_row(
    client: httpx.Client, moderator: dict[str, Any], db: Any
) -> None:
    """`moderation_cases` has no foreign key: the endpoint has to check (ADR-147)."""
    missing = 999_999_999
    for path in (
        f"/api/v1/moderation/queue/{missing}/claim",
        f"/api/v1/moderation/queue/{missing}/release",
        f"/api/v1/moderation/chapters/{missing}/claim",
        f"/api/v1/moderation/chapters/{missing}/release",
    ):
        refused = request(client, "POST", path, token=moderator["token"])
        assert_error(refused, 404, "NOT_FOUND")

    rows = db.execute(
        text(
            "SELECT COUNT(*) FROM moderation_cases WHERE target_id = :id"
            " AND target_type IN ('story', 'chapter')"
        ),
        {"id": missing},
    ).scalar_one()
    assert rows == 0, "a claim on an unknown id left a moderation_cases row behind"



# ── reopen ────────────────────────────────────────────────────────────────


def test_a_reopen_needs_a_reason_and_an_automated_decision(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    story = _submitted(client, author)
    path = f"/api/v1/moderation/queue/{story['id']}/reopen"

    # A submission that no machine decided cannot be reopened.
    refused = request(client, "POST", path, token=moderator["token"], json={"reason": "another look"})
    assert_error(refused, 409, "REOPEN_NOT_ALLOWED")

    # The reason is checked before the state, and it is mandatory.
    no_reason = request(client, "POST", path, token=moderator["token"], json={"reason": "  "})
    assert_error(no_reason, 422, "VALIDATION_ERROR")
    assert no_reason.json()["error"]["field"] == "reason"


def test_reopen_returns_an_auto_approved_story_to_the_human_queue(
    client: httpx.Client,
    admin: dict[str, Any],
    author: dict[str, Any],
    moderator: dict[str, Any],
    mint: Callable[..., dict[str, Any]],
) -> None:
    """The automated decision is undone by a person, with a reason and an audit row."""
    assert (
        request(client, "PATCH", MODE_PATH, token=admin["token"], json={"mode": "auto"}).status_code
        == 200
    )
    story = _submitted(client, author)
    key = mint("moderation:review")["key"]
    review = with_service_key(
        client,
        "POST",
        REVIEW_PATH,
        key,
        json={
            "target_type": "story",
            "target_id": story["id"],
            "submission_revision": story["submission_revision"],
            "source": "ai",
            "decision": "approve",
            "priority": "normal",
            "confidence": 0.95,
            "summary": "Nothing in the submission breaks a content rule.",
            "checks": [{"name": "age_of_majority", "result": "pass", "detail": "no minor present"}],
        },
    )
    assert review.status_code == 201, review.text
    assert review.json()["ai_status"] == "auto_approved"
    assert _story(client, author["token"], story["id"])["status"] == "published"

    reopened = request(
        client,
        "POST",
        f"/api/v1/moderation/queue/{story['id']}/reopen",
        token=moderator["token"],
        json={"reason": "Reader complaint about chapter two."},
    )
    assert reopened.status_code == 200, reopened.text
    body = reopened.json()
    assert body["status"] == "pending_review"
    assert body["ai_status"] == "needs_human"
    assert body["ai_human_agreed"] is False
    assert body["resolved_by_id"] == moderator["id"]

    # The decision is in the audit log, with the reason and the state it came from.
    audit = request(
        client,
        "GET",
        "/api/v1/admin/audit-log",
        token=admin["token"],
        params={"action": "moderation_reopen", "limit": 50},
    )
    assert audit.status_code == 200, audit.text
    rows = [row for row in audit.json() if row.get("target_id") == story["id"]]
    assert rows, "no moderation_reopen audit row"
    assert rows[0]["details"]["reason"] == "Reader complaint about chapter two."
    assert rows[0]["details"]["from"] == "auto_approved"



# ── notes ─────────────────────────────────────────────────────────────────


def test_notes_accept_a_sanction_proposal_and_reject_an_unknown_kind(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    """`sanction_proposal` is the contract's word; `proposal` is refused, not 500 (ADR-147)."""
    story = _submitted(client, author)

    proposal = request(
        client,
        "POST",
        NOTES_PATH,
        token=moderator["token"],
        json={
            "target_type": "story",
            "target_id": story["id"],
            "kind": "sanction_proposal",
            "body": "Suggest a 7-day suspension: repeated rule breaches.",
        },
    )
    assert proposal.status_code == 201, proposal.text
    assert proposal.json()["kind"] == "sanction_proposal"
    assert proposal.json()["author_user_id"] == moderator["id"]

    note = request(
        client,
        "POST",
        NOTES_PATH,
        token=moderator["token"],
        json={
            "target_type": "story",
            "target_id": story["id"],
            "body": "<script>alert(1)</script>Read the first chapter again.",
        },
    )
    assert note.status_code == 201, note.text
    assert note.json()["kind"] == "note"
    assert "<script" not in note.json()["body"], "markup survived the sanitiser"

    unknown = request(
        client,
        "POST",
        NOTES_PATH,
        token=moderator["token"],
        json={"target_type": "story", "target_id": story["id"], "kind": "proposal", "body": "x"},
    )
    assert_error(unknown, 422, "VALIDATION_ERROR")
    assert unknown.json()["error"]["field"] == "kind"

    empty = request(
        client,
        "POST",
        NOTES_PATH,
        token=moderator["token"],
        json={"target_type": "story", "target_id": story["id"], "body": "   "},
    )
    assert_error(empty, 422, "VALIDATION_ERROR")
    assert empty.json()["error"]["field"] == "body"

    too_long = request(
        client,
        "POST",
        NOTES_PATH,
        token=moderator["token"],
        json={"target_type": "story", "target_id": story["id"], "body": "x" * 2001},
    )
    assert_error(too_long, 422, "VALIDATION_ERROR")
    assert too_long.json()["error"]["field"] == "body"

    # The list is the same vocabulary: everything, then only the proposals.
    listed = request(
        client,
        "GET",
        NOTES_PATH,
        token=moderator["token"],
        params={"target_type": "story", "target_id": story["id"]},
    )
    assert listed.status_code == 200, listed.text
    kinds = [item["kind"] for item in listed.json()]
    assert "sanction_proposal" in kinds and "note" in kinds, kinds

    proposals_only = request(
        client,
        "GET",
        NOTES_PATH,
        token=moderator["token"],
        params={"target_type": "story", "target_id": story["id"], "kind": "sanction_proposal"},
    )
    assert proposals_only.status_code == 200, proposals_only.text
    assert [item["kind"] for item in proposals_only.json()] == ["sanction_proposal"] * len(
        proposals_only.json()
    )
    assert any(item["kind"] == "sanction_proposal" for item in proposals_only.json())

    bad_filter = request(
        client,
        "GET",
        NOTES_PATH,
        token=moderator["token"],
        params={"target_type": "story", "target_id": story["id"], "kind": "proposal"},
    )
    assert_error(bad_filter, 422, "VALIDATION_ERROR")
    assert bad_filter.json()["error"]["field"] == "kind"

