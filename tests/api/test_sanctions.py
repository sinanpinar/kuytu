"""A sanction must end the session, not just the next login (B-89).

`login` had always refused a banned or suspended account. Nothing else did: a token issued before
the sanction kept working, and `POST /auth/refresh` handed out a *new* one, so the account could
write, comment and spend coins for the whole refresh lifetime (30 days, rolling). The audit
reproduction bought coins with a banned account and answered `201`.

The rule now lives in one place (`service::auth::account_block`) and three callers enforce it:
`login`, `refresh` and the `VerifiedUser` write gate. These specs walk the reproduction, then check
the boundaries the fix must not cross — reading stays open, and a *shadow* ban stays silent.
"""

from __future__ import annotations

import uuid
from datetime import UTC, datetime, timedelta
from typing import Any

import httpx
from support import assert_error, register, request


def _ban(client: httpx.Client, moderator_token: str, user_id: int) -> httpx.Response:
    return request(
        client,
        "POST",
        f"/api/v1/admin/users/{user_id}/ban",
        token=moderator_token,
        json={"reason": "Sanction spec."},
    )


def _refresh(client: httpx.Client, refresh_token: str) -> httpx.Response:
    return request(client, "POST", "/api/v1/auth/refresh", json={"refresh_token": refresh_token})


def _write(client: httpx.Client, token: str) -> httpx.Response:
    """A cheap write that needs nothing but a valid, write-eligible session."""
    return request(
        client,
        "PATCH",
        "/api/v1/users/me",
        token=token,
        json={"display_name": "still here"},
    )


def _buy(client: httpx.Client, token: str) -> httpx.Response:
    """The exact call the audit made: it answered 201 for a banned account."""
    return request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=token,
        json={"coins": 100, "idempotency_key": uuid.uuid4().hex},
    )


def test_ban_ends_the_refresh_session(client: httpx.Client, moderator: dict[str, Any]) -> None:
    """The reproduction's first half: a pre-ban refresh token must not mint a new access token."""
    target = register(client, prefix="e2e_sanction")
    banned = _ban(client, moderator["token"], target["id"])
    assert banned.status_code == 200, banned.text
    assert banned.json()["banned_at"] is not None

    refused = _refresh(client, target["refresh_token"])
    assert_error(refused, 401, "UNAUTHORIZED")
    assert "access_token" not in refused.json(), "a sanction must not mint a token"


def test_ban_blocks_writing_with_the_pre_ban_access_token(
    client: httpx.Client, moderator: dict[str, Any]
) -> None:
    """An access token minted minutes before the ban must stop writing immediately."""
    target = register(client, prefix="e2e_sanction")
    # Proves the token worked: otherwise a 401 after the ban would prove nothing.
    assert _write(client, target["token"]).status_code == 200

    assert _ban(client, moderator["token"], target["id"]).status_code == 200

    assert_error(_write(client, target["token"]), 401, "UNAUTHORIZED")


def test_a_banned_account_cannot_spend_coins(
    client: httpx.Client, moderator: dict[str, Any]
) -> None:
    """The audit's worst outcome: `POST /wallet/purchase` answered 201 for a banned account."""
    target = register(client, prefix="e2e_sanction")
    assert _ban(client, moderator["token"], target["id"]).status_code == 200

    assert_error(_buy(client, target["token"]), 401, "UNAUTHORIZED")


def test_suspend_ends_the_session_too(client: httpx.Client, moderator: dict[str, Any]) -> None:
    """A suspension is a ban with an end date; a live session makes it 15 minutes long."""
    target = register(client, prefix="e2e_sanction")
    until = (datetime.now(UTC) + timedelta(days=1)).isoformat()
    suspended = request(
        client,
        "POST",
        f"/api/v1/admin/users/{target['id']}/suspend",
        token=moderator["token"],
        json={"reason": "Sanction spec.", "until": until},
    )
    assert suspended.status_code == 200, suspended.text

    assert_error(_refresh(client, target["refresh_token"]), 401, "UNAUTHORIZED")
    assert_error(_write(client, target["token"]), 401, "UNAUTHORIZED")


def test_reading_stays_open_after_a_sanction(
    client: httpx.Client, moderator: dict[str, Any]
) -> None:
    """The fix must not become a total lockout: GET is never gated by the sanction.

    This is the boundary the extractor comment defends — a banned reader may still load the
    document that tells them they are banned, instead of an API that fails every call.
    """
    target = register(client, prefix="e2e_sanction")
    assert _ban(client, moderator["token"], target["id"]).status_code == 200

    me = request(client, "GET", "/api/v1/users/me", token=target["token"])
    assert me.status_code == 200, me.text
    assert me.json()["id"] == target["id"]


def test_unban_requires_a_fresh_login(
    client: httpx.Client, moderator: dict[str, Any]
) -> None:
    """Lifting the ban restores the account but not the revoked session."""
    target = register(client, prefix="e2e_sanction")
    assert _ban(client, moderator["token"], target["id"]).status_code == 200

    lifted = request(
        client, "POST", f"/api/v1/admin/users/{target['id']}/unban", token=moderator["token"]
    )
    assert lifted.status_code == 200, lifted.text

    # The session was revoked by the ban, so it stays revoked after the unban.
    assert_error(_refresh(client, target["refresh_token"]), 401, "UNAUTHORIZED")

    # A fresh login works, and the new session writes normally.
    fresh = request(
        client,
        "POST",
        "/api/v1/auth/login",
        json={"identifier": target["email"], "password": target["password"]},
    )
    assert fresh.status_code == 200, fresh.text
    assert _write(client, fresh.json()["access_token"]).status_code == 200


def test_a_shadow_ban_does_not_end_the_session(
    client: httpx.Client, moderator: dict[str, Any]
) -> None:
    """A shadow ban is deliberately invisible, so it must not sign the account out."""
    target = register(client, prefix="e2e_sanction")
    shadowed = request(
        client,
        "POST",
        f"/api/v1/admin/users/{target['id']}/shadow-ban",
        token=moderator["token"],
        json={"reason": "Sanction spec.", "enabled": True},
    )
    assert shadowed.status_code == 200, shadowed.text

    assert _refresh(client, target["refresh_token"]).status_code == 200
    assert _write(client, target["token"]).status_code == 200
