"""The automation mode: who may change it, what a change does, and what it gates.

Two items that ADR-108's report made visible. `PATCH /admin/automation/mode` was called by no test
at all — the route, its audit entry and its "selecting the current mode is a no-op" rule had never
run. And `service/automation_rules.rs` sat at 0.00 % under the API suite because the only caller of
`POST /moderation/reviews` was a browser spec writing as a **human**, so the machine half of the
rules — `mode_allows_decision`, `evaluate_approve`, `evaluate_reject` — never executed.

The two are one change because they are one subject: the mode is only meaningful through what it
refuses, and the refusals can only be reached by writing the mode.

What the code requires, and therefore what these specs assert:

* a machine may write `ai`/`rule` and never `human`; a person may write `human` and never `ai`/`rule`
  (`review::ensure_source`);
* in `off` even *recording* a review is refused, in `shadow`/`assist` the review is recorded but a
  decision is not applied, and only `auto` may apply one (`automation_rules::mode_allows_*`);
* the mode gates machines only — a human moderator is never blocked by it.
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
    request,
    submit_story,
    with_service_key,
)

STATUS_PATH = "/api/v1/admin/automation/status"
MODE_PATH = "/api/v1/admin/automation/mode"
REVIEW_PATH = "/api/v1/moderation/reviews"


@pytest.fixture(autouse=True)
def restore_mode(db: Any) -> Iterator[None]:
    """Put `AUTOMATION_MODE` back exactly as it was, row and all.

    The suite normally runs against the **development** stack (ADR-105), so a spec that left `auto`
    behind would switch on machine decisions for every later run — a silent product change, and the
    opposite of ADR-076's "a test configures what it needs and puts it back". Restoring the previous
    value is not enough on its own: a fresh database has no row, and the code reads that absence as
    `shadow`, so the teardown deletes the row when there was none.
    """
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
                " updated_at) VALUES ('app', 'AUTOMATION_MODE', :value, 0, NULL, UTC_TIMESTAMP())"
            ),
            {"value": before[0]},
        )
    db.commit()


def _mode_of(client: httpx.Client, token: str) -> str:
    response = request(client, "GET", STATUS_PATH, token=token)
    assert response.status_code == 200, response.text
    return response.json()["mode"]


def _set_mode(client: httpx.Client, token: str, mode: str) -> httpx.Response:
    return request(client, "PATCH", MODE_PATH, token=token, json={"mode": mode})


def _mode_audit(client: httpx.Client, token: str) -> list[dict[str, Any]]:
    response = request(
        client,
        "GET",
        "/api/v1/admin/audit-log",
        token=token,
        params={"action": "automation_mode_change", "limit": 50},
    )
    assert response.status_code == 200, response.text
    return response.json()


def _submitted(client: httpx.Client, author: dict[str, Any]) -> dict[str, Any]:
    """A submitted story: the only target the auto-approve rule accepts."""
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    return submit_story(client, author["token"], story["id"])


def _machine_review(
    client: httpx.Client, key: str, story: dict[str, Any], **overrides: Any
) -> httpx.Response:
    """A review written by a service key — the machine path, with everything the rules need.

    `confidence` 0.95 clears the default 0.9 threshold and every check passes, so the only thing
    that can refuse this review is the mode itself.
    """
    payload: dict[str, Any] = {
        "target_type": "story",
        "target_id": story["id"],
        "submission_revision": story["submission_revision"],
        "source": "ai",
        "decision": "approve",
        "priority": "normal",
        "confidence": 0.95,
        "summary": "Nothing in the submission breaks a content rule.",
        "checks": [{"name": "age_of_majority", "result": "pass", "detail": "no minor present"}],
    }
    payload.update(overrides)
    return with_service_key(client, "POST", REVIEW_PATH, key, json=payload)


# ── The mode is an admin switch, and it says so ───────────────────────────


def test_only_an_admin_can_change_the_mode(
    client: httpx.Client, admin: dict[str, Any], moderator: dict[str, Any]
) -> None:
    before = _mode_of(client, admin["token"])

    refused = _set_mode(client, moderator["token"], "auto")
    assert_error(refused, 403, "FORBIDDEN")
    assert _mode_of(client, admin["token"]) == before

    allowed = _set_mode(client, admin["token"], "assist")
    assert allowed.status_code == 200, allowed.text
    assert allowed.json()["mode"] == "assist"


def test_an_unknown_mode_is_refused_and_changes_nothing(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    assert _set_mode(client, admin["token"], "shadow").status_code == 200

    refused = _set_mode(client, admin["token"], "turbo")
    assert_error(refused, 422, "VALIDATION_ERROR")
    assert refused.json()["error"]["field"] == "mode"
    assert _mode_of(client, admin["token"]) == "shadow"


def test_changing_the_mode_is_visible_on_the_next_read(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """No cache: the mode is a settings row, so the next read has to see the write."""
    for mode in ("shadow", "assist", "auto", "off"):
        response = _set_mode(client, admin["token"], mode)
        assert response.status_code == 200, response.text
        assert response.json()["mode"] == mode
        assert _mode_of(client, admin["token"]) == mode


def test_a_mode_change_is_audited_with_both_values(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    assert _set_mode(client, admin["token"], "shadow").status_code == 200
    assert _set_mode(client, admin["token"], "auto").status_code == 200

    entries = _mode_audit(client, admin["token"])
    assert entries, "the mode change wrote no audit entry"
    latest = entries[0]
    assert latest["target_type"] == "automation_settings"
    assert latest["details"]["from"] == "shadow"
    assert latest["details"]["to"] == "auto"


def test_the_audit_order_is_newest_first_even_within_one_second(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """Three writes in one second must still read back newest-first (ADR-134).

    `created_at` is a `datetime`, so every administrative act inside one second produces a tie and
    the database is free to return tied rows in any order. The log used to order by `created_at`
    alone: this spec's three writes shared a timestamp and `entries[0]` was an *older* entry —
    observed 2026-12-03 as `from: 'auto'` where the write said `shadow`. The ordering now breaks the
    tie on `id`, which is monotonic on an append-only table, so the newest write is the newest row.

    Deliberately three writes rather than two: a two-row tie can land in the right order by luck.
    """
    transitions = [("off", "shadow"), ("shadow", "assist"), ("assist", "auto")]
    for source, target in transitions:
        assert _set_mode(client, admin["token"], source).status_code == 200
        assert _set_mode(client, admin["token"], target).status_code == 200

    entries = _mode_audit(client, admin["token"])[: len(transitions)]
    assert [entry["details"]["to"] for entry in entries] == ["auto", "assist", "shadow"]
    assert [entry["details"]["from"] for entry in entries] == ["assist", "shadow", "off"]
    # `id` descends with the page, so a pager cannot show one row twice.
    ids = [entry["id"] for entry in _mode_audit(client, admin["token"])]
    assert ids == sorted(ids, reverse=True), ids


def test_setting_the_same_mode_again_writes_no_audit_entry(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A no-op is a no-op: an audit trail of "shadow → shadow" entries hides the real changes."""
    assert _set_mode(client, admin["token"], "shadow").status_code == 200
    before = len(_mode_audit(client, admin["token"]))

    again = _set_mode(client, admin["token"], "shadow")
    assert again.status_code == 200, again.text
    assert again.json()["mode"] == "shadow"
    assert len(_mode_audit(client, admin["token"])) == before


# ── What the mode gates: the machine half of the rules ────────────────────


def test_the_mode_gates_a_machine_decision(
    client: httpx.Client,
    admin: dict[str, Any],
    author: dict[str, Any],
    mint: Callable[..., dict[str, Any]],
) -> None:
    """The matrix, one fresh submission per mode — a review is keyed by target + revision.

    `off` refuses the *review itself*; `shadow` and `assist` record it but refuse to apply the
    decision; `auto` applies it and publishes the story. The refusal codes are the contract n8n
    reads, so each one is asserted by name rather than by status alone.
    """
    key = mint("moderation:review")["key"]

    expected = {
        "off": ("AUTOMATION_DISABLED", "Automation is switched off"),
        "shadow": ("AUTOMATION_MODE_SHADOW", "recommendations only"),
        "assist": ("AUTOMATION_MODE_ASSIST", "recommendations only"),
    }
    for mode, (code, sentence) in expected.items():
        assert _set_mode(client, admin["token"], mode).status_code == 200
        story = _submitted(client, author)

        refused = _machine_review(client, key, story)
        assert_error(refused, 409, code)
        assert sentence in refused.json()["error"]["message"], refused.text

        # Nothing was decided and nothing was published.
        current = request(client, "GET", f"/api/v1/stories/{story['id']}", token=author["token"])
        assert current.json()["status"] != "published", f"mode {mode} published the story"

    assert _set_mode(client, admin["token"], "auto").status_code == 200
    story = _submitted(client, author)
    applied = _machine_review(client, key, story)
    assert applied.status_code == 201, applied.text
    body = applied.json()
    assert body["automated"] is True
    assert body["applied"] is True
    assert body["ai_status"] == "auto_approved"

    published = request(client, "GET", f"/api/v1/stories/{story['id']}", token=author["token"])
    assert published.json()["status"] == "published", published.text


def test_auto_mode_still_refuses_below_the_threshold(
    client: httpx.Client,
    admin: dict[str, Any],
    author: dict[str, Any],
    mint: Callable[..., dict[str, Any]],
) -> None:
    """`auto` is permission, not an override: the rules still decide.

    Both refusals are `AUTOMATION_RULES_REFUSED`, and both leave the story unpublished — the mode
    said yes and the rule said no, which is the whole point of having two layers.
    """
    assert _set_mode(client, admin["token"], "auto").status_code == 200
    key = mint("moderation:review")["key"]

    low = _machine_review(client, key, _submitted(client, author), confidence=0.5)
    assert_error(low, 409, "AUTOMATION_RULES_REFUSED")
    assert "Confidence below the threshold" in low.json()["error"]["message"]

    high = _machine_review(client, key, _submitted(client, author), priority="high")
    assert_error(high, 409, "AUTOMATION_RULES_REFUSED")
    assert "High-priority cases need a human" in high.json()["error"]["message"]

    # An unknown check is not a pass: the rule demands every check to pass.
    unknown = _machine_review(
        client,
        key,
        _submitted(client, author),
        checks=[{"name": "age_of_majority", "result": "unknown", "detail": "ambiguous"}],
    )
    assert_error(unknown, 409, "AUTOMATION_RULES_REFUSED")
    assert "Every check must pass" in unknown.json()["error"]["message"]


def test_the_mode_never_gates_a_human(
    client: httpx.Client, admin: dict[str, Any], author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    """Automation is switched off, and a moderator reviews anyway.

    The mode governs machine authority only (`service::automation`'s own doc comment). A human
    review records `applied: false`: it is a statement about the case, and the decision itself
    still goes through the moderation endpoints — which is why this spec asserts the review was
    written, not that the story was published.
    """
    assert _set_mode(client, admin["token"], "off").status_code == 200
    story = _submitted(client, author)

    review = request(
        client,
        "POST",
        REVIEW_PATH,
        token=moderator["token"],
        json={
            "target_type": "story",
            "target_id": story["id"],
            "submission_revision": story["submission_revision"],
            "source": "human",
            "decision": "approve",
            "priority": "normal",
            "summary": "Read it end to end; nothing to flag.",
        },
    )
    assert review.status_code == 201, review.text
    body = review.json()
    assert body["automated"] is False
    assert body["applied"] is False

    # The complement: a machine may not claim to be a person, and a person may not claim to be one.
    impersonating = request(
        client,
        "POST",
        REVIEW_PATH,
        token=moderator["token"],
        json={
            "target_type": "story",
            "target_id": story["id"],
            "submission_revision": story["submission_revision"],
            "source": "ai",
            "decision": "approve",
        },
    )
    assert_error(impersonating, 403, "FORBIDDEN")
    assert "Only a service key" in impersonating.json()["error"]["message"]
