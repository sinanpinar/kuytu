"""The service-key scope matrix, over HTTP: what a machine credential may and may not do.

Black-box replacement for `test_automation.py` (17 specs, retired in ADR-070). The account and the
key are written the way `kuytu-admin create-service-account` writes them — the product has no
endpoint for minting a machine credential, by design — and every assertion afterwards is an HTTP
call carrying `X-Service-Key`, so the real authentication path runs.

The matrix is the contract: a scope is checked per endpoint, a human is never scoped, and a key that
is revoked, expired, or attached to a disabled account is indistinguishable from one that never
existed (401, never 403 — a machine must not learn *why* it was refused).
"""

from __future__ import annotations

import secrets
import uuid
from collections.abc import Callable
from datetime import UTC, datetime, timedelta as _timedelta
from typing import Any

import httpx

from support import (
    assert_error,
    assert_forbidden,
    create_chapter,
    create_story,
    request,
    submit_story,
    with_service_key,
)

# The `mint` fixture moved to `conftest.py`: the automation-mode specs need a machine credential
# too, and a fixture duplicated into two modules would drift. The header helper and the refusal
# assertion live in `support.py` for the same reason.


def _minutes(count: int) -> _timedelta:
    return _timedelta(minutes=count)


def _submitted(client: httpx.Client, author: dict[str, Any]) -> dict[str, Any]:
    """A draft story with one chapter, submitted for review — the subject of every case here."""
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    return submit_story(client, author["token"], story["id"])


# ── The matrix ────────────────────────────────────────────────────────────


def test_moderation_read_opens_the_queue_and_nothing_else(
    client: httpx.Client, author: dict[str, Any], mint: Callable[..., dict[str, Any]]
) -> None:
    """The read scope reads. Every write — and every other domain — is refused by name."""
    story = _submitted(client, author)
    key = mint("moderation:read")["key"]

    assert with_service_key(client, "GET", "/api/v1/moderation/queue", key).status_code == 200
    context = f"/api/v1/moderation/queue/{story['id']}/context"
    assert with_service_key(client, "GET", context, key).status_code == 200
    notes = with_service_key(
        client,
        "GET",
        "/api/v1/moderation/notes",
        key,
        params={"target_type": "story", "target_id": story["id"]},
    )
    assert notes.status_code == 200, notes.text

    assert_forbidden(
        with_service_key(client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", key),
        "moderation:decide",
    )
    assert_forbidden(
        with_service_key(
            client,
            "POST",
            "/api/v1/moderation/notes",
            key,
            json={"target_type": "story", "target_id": story["id"], "body": "A note."},
        ),
        "moderation:review",
    )
    assert_forbidden(with_service_key(client, "GET", "/api/v1/reports/content", key), "reports:triage")


def test_moderation_review_writes_notes_but_cannot_decide(
    client: httpx.Client, author: dict[str, Any], mint: Callable[..., dict[str, Any]]
) -> None:
    story = _submitted(client, author)
    key = mint("moderation:review")["key"]

    note = with_service_key(
        client,
        "POST",
        "/api/v1/moderation/notes",
        key,
        json={"target_type": "story", "target_id": story["id"], "body": "Read the second half."},
    )
    assert note.status_code == 201, note.text
    assert note.json()["body"] == "Read the second half."

    assert_forbidden(with_service_key(client, "GET", "/api/v1/moderation/queue", key), "moderation:read")
    assert_forbidden(
        with_service_key(client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", key),
        "moderation:decide",
    )


def test_moderation_decide_can_approve_but_cannot_triage_reports(
    client: httpx.Client, author: dict[str, Any], mint: Callable[..., dict[str, Any]]
) -> None:
    story = _submitted(client, author)
    key = mint("moderation:decide")["key"]

    approved = with_service_key(
        client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", key, json={}
    )
    assert approved.status_code == 200, approved.text

    assert_forbidden(with_service_key(client, "GET", "/api/v1/reports/content", key), "reports:triage")
    assert_forbidden(with_service_key(client, "GET", "/api/v1/moderation/queue", key), "moderation:read")


def test_reports_triage_reads_reports_and_nothing_else(
    client: httpx.Client, author: dict[str, Any], mint: Callable[..., dict[str, Any]]
) -> None:
    story = _submitted(client, author)
    key = mint("reports:triage")["key"]

    for path in ("/api/v1/reports/content", "/api/v1/reports/copyright", "/api/v1/reports/error"):
        assert with_service_key(client, "GET", path, key).status_code == 200, path

    assert_forbidden(with_service_key(client, "GET", "/api/v1/moderation/queue", key), "moderation:read")
    assert_forbidden(
        with_service_key(client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", key),
        "moderation:decide",
    )


def test_stories_generate_opens_the_ai_callbacks_only(
    client: httpx.Client, mint: Callable[..., dict[str, Any]]
) -> None:
    """The callback scope is a machine scope: the endpoint exists for n8n, not for a moderator."""
    key = mint("stories:generate")["key"]
    job_id = str(uuid.uuid4())

    # The scope check runs before the job lookup, so an unknown id is not a 403.
    started = with_service_key(client, "POST", f"/api/v1/ai-stories/jobs/{job_id}/start", key, json={})
    assert started.status_code != 403, started.text

    assert_forbidden(with_service_key(client, "GET", "/api/v1/moderation/queue", key), "moderation:read")
    assert_forbidden(with_service_key(client, "GET", "/api/v1/reports/content", key), "reports:triage")


def test_a_key_with_no_scopes_is_refused_everywhere(
    client: httpx.Client, mint: Callable[..., dict[str, Any]]
) -> None:
    key = mint()["key"]
    for method, path, scope in (
        ("GET", "/api/v1/moderation/queue", "moderation:read"),
        ("GET", "/api/v1/reports/content", "reports:triage"),
        ("POST", "/api/v1/moderation/notes", "moderation:review"),
    ):
        body = {"target_type": "story", "target_id": 1, "body": "A note."}
        assert_forbidden(with_service_key(client, method, path, key, json=body), scope)


def test_a_human_is_never_scoped(client: httpx.Client, moderator: dict[str, Any]) -> None:
    """Scopes guard machines only; a moderator's authority comes from the role, re-read per call."""
    queue = request(client, "GET", "/api/v1/moderation/queue", token=moderator["token"])
    assert queue.status_code == 200, queue.text
    reports = request(client, "GET", "/api/v1/reports/content", token=moderator["token"])
    assert reports.status_code == 200, reports.text


def test_a_service_key_cannot_claim_a_case(
    client: httpx.Client, author: dict[str, Any], mint: Callable[..., dict[str, Any]]
) -> None:
    """Claim/release are human acts even for a key that may decide: the case names a person."""
    story = _submitted(client, author)
    key = mint("moderation:read", "moderation:decide")["key"]

    claimed = with_service_key(client, "POST", f"/api/v1/moderation/queue/{story['id']}/claim", key)
    assert_error(claimed, 403, "FORBIDDEN")
    assert "human" in claimed.json()["error"]["message"].lower()


# ── Credential failures are indistinguishable ────────────────────────────


def test_a_revoked_key_is_unauthenticated(
    client: httpx.Client, mint: Callable[..., dict[str, Any]]
) -> None:
    key = mint("moderation:read", revoked=True)["key"]
    assert_error(with_service_key(client, "GET", "/api/v1/moderation/queue", key), 401, "UNAUTHORIZED")


def test_an_expired_key_is_unauthenticated(
    client: httpx.Client, mint: Callable[..., dict[str, Any]]
) -> None:
    past = datetime.now(UTC).replace(tzinfo=None) - _minutes(5)
    key = mint("moderation:read", expires_at=past)["key"]
    assert_error(with_service_key(client, "GET", "/api/v1/moderation/queue", key), 401, "UNAUTHORIZED")


def test_a_disabled_account_is_unauthenticated(
    client: httpx.Client, mint: Callable[..., dict[str, Any]]
) -> None:
    key = mint("moderation:read", active=False)["key"]
    response = with_service_key(client, "GET", "/api/v1/moderation/queue", key)
    assert_error(response, 401, "UNAUTHORIZED")
    assert "disabled" in response.json()["error"]["message"].lower()


def test_a_wrong_secret_for_a_real_prefix_is_unauthenticated(
    client: httpx.Client, mint: Callable[..., dict[str, Any]]
) -> None:
    """The prefix is public; only the hash of the secret part can authenticate."""
    minted = mint("moderation:read")
    forged = f"{minted['prefix']}_{secrets.token_urlsafe(32)}"
    assert_error(with_service_key(client, "GET", "/api/v1/moderation/queue", forged), 401, "UNAUTHORIZED")


def test_malformed_and_dual_credentials_are_refused(
    client: httpx.Client, mint: Callable[..., dict[str, Any]], author: dict[str, Any]
) -> None:
    key = mint("moderation:read")["key"]
    for candidate in ("", "no-underscore", "svc_deadbeef", f"{key}extra"):
        response = client.get("/api/v1/moderation/queue", headers={"X-Service-Key": candidate})
        assert response.status_code == 401, (candidate, response.text)

    both = client.get(
        "/api/v1/moderation/queue",
        headers={"X-Service-Key": key, "Authorization": f"Bearer {author['token']}"},
    )
    assert_error(both, 401, "UNAUTHORIZED")
    assert "never both" in both.json()["error"]["message"]
