"""The account-finalise sweep, end to end: prepare → `kuytu-worker --once account_finalise`.

Why this is not a pytest spec: finalising a deleted account happens in the worker after the grace
window, which a black-box test cannot wait out. The only honest way to exercise `purge` — the hard
delete with its fifteen statements — is to age the row and run the real binary, exactly like the AI
timeout sweep (ADR-074).

It exists because the purge was **broken and nobody noticed** (F-97): its statement list still named
`content_reports`, `error_reports`, `copyright_reports` and per-row `assigned_to_id` columns that
ADR-046 had removed, so every purge died on "table doesn't exist" and a reader with no financial
history was never finalised.

    python /tests/account_roundtrip.py prepare          # → JSON state on stdout
    docker compose … run --rm worker --once account_finalise
    python /tests/account_roundtrip.py verify '<state>' # → "ok <user_id>"
"""

from __future__ import annotations

import json
import os
import sys
import time
from typing import Any

import httpx
from sqlalchemy import text

import dbtools
from support import PASSWORD, publish_story, request, unique

API_URL = os.environ.get("API_BASE_URL") or os.environ.get("API_INTERNAL_URL", "http://api:8000")
ADMIN_EMAIL = os.environ["E2E_ADMIN_EMAIL"]
ADMIN_PASSWORD = os.environ["E2E_ADMIN_PASSWORD"]


def _client() -> httpx.Client:
    return httpx.Client(base_url=API_URL, timeout=30.0)


def _admin_token(client: httpx.Client) -> str:
    """Log in, waiting out a 429.

    The API suite and the other round trips share one client IP, so the login bucket can already be
    spent when this runs; the limiter is the product's, so the test waits instead of weakening it
    (ADR-077).
    """
    for attempt in range(1, 5):
        response = request(
            client,
            "POST",
            "/api/v1/auth/login",
            json={"email": ADMIN_EMAIL, "password": ADMIN_PASSWORD},
        )
        if response.status_code == 200:
            return response.json()["access_token"]
        if response.status_code != 429 or attempt == 4:
            raise SystemExit(f"admin login failed: {response.status_code} {response.text}")
        time.sleep(20)
    raise SystemExit("admin login never succeeded")


def _register(client: httpx.Client) -> tuple[int, str, str]:
    """A confirmed reader: the pending-step shape is the only way to create an account."""
    handle = unique("e2e_purge")
    email = f"{handle}@kuytu.dev"
    registered = request(
        client,
        "POST",
        "/api/v1/auth/register",
        json={
            "username": handle,
            "email": email,
            "password": PASSWORD,
            "accept_terms": True,
        },
    )
    assert registered.status_code == 202, registered.text
    pending = registered.json()
    confirmed = request(
        client,
        "POST",
        "/api/v1/auth/register/confirm",
        json={"registration_id": pending["registration_id"], "code": pending["verification_code"]},
    )
    assert confirmed.status_code == 201, confirmed.text
    body = confirmed.json()
    return body["user"]["id"], body["access_token"], email


def prepare() -> None:
    """A reader with both report kinds and no financial history, then deleted.

    Every statement the purge runs has to be reachable from this state, which is what makes the
    round trip a real test of the list rather than a test of the last bug.
    """
    with _client() as client:
        admin = _admin_token(client)
        user_id, token, email = _register(client)
        handle = email.split("@")[0]

        published = publish_story(client, admin, admin)
        story_id = published["story"]["id"]

        content = request(
            client,
            "POST",
            "/api/v1/reports/content",
            token=token,
            json={
                "target_type": "story",
                "target_id": story_id,
                "policy_clause": "harassment",
                "reason": "Filed by the account that is about to be purged.",
            },
        )
        assert content.status_code == 201, content.text

        notice = request(
            client,
            "POST",
            "/api/v1/reports/copyright",
            token=token,
            json={
                "target_type": "story",
                "target_id": story_id,
                "full_name": handle,
                "contact_email": email,
                "copyright_work": "A novel",
                "description": "Filed by the account that is about to be purged.",
                "good_faith_statement": "I believe in good faith this use is unauthorised.",
                "signature": handle,
            },
        )
        assert notice.status_code == 201, notice.text
        notice_id = notice.json()["id"]

        deleted = request(
            client,
            "DELETE",
            "/api/v1/users/me",
            token=token,
            json={"password": PASSWORD, "confirm": "delete"},
        )
        assert deleted.status_code == 202, deleted.text

    # Age the account past the grace window: no endpoint can do it, which is the point of the window.
    with dbtools.create_session() as session:
        session.execute(
            text("UPDATE users SET deleted_at = NOW() - INTERVAL 400 DAY WHERE id = :id"),
            {"id": user_id},
        )
        session.commit()

    print(json.dumps({"user_id": user_id, "notice_id": notice_id, "email": email}))


def verify(state: str) -> None:
    data: dict[str, Any] = json.loads(state)
    user_id = data["user_id"]

    with dbtools.create_session() as session:
        row = session.execute(
            text("SELECT username, email FROM users WHERE id = :id"), {"id": user_id}
        ).fetchone()
        if row is not None:
            # Purged is the expected outcome; anonymising instead is the documented fallback.
            assert row.username == f"deleted_{user_id}", f"neither purged nor anonymised: {row}"
            assert row.email == f"deleted+{user_id}@invalid.local", row.email

        notice = session.execute(
            text("SELECT reporter_id FROM reports WHERE id = :id"), {"id": data["notice_id"]}
        ).fetchone()
        assert notice is not None, "a copyright notice is a legal record: it must survive"
        assert notice.reporter_id is None, "the notice must be detached from the deleted account"

        leftovers = session.execute(
            text(
                "SELECT COUNT(*) FROM reports "
                "WHERE reporter_id = :id AND kind IN ('content', 'error')"
            ),
            {"id": user_id},
        ).scalar_one()
        assert leftovers == 0, f"{leftovers} reader report(s) survived the purge"

    print(f"ok {user_id}")


def main() -> None:
    if len(sys.argv) < 2:
        raise SystemExit("usage: account_roundtrip.py prepare|verify '<state>'")
    if sys.argv[1] == "prepare":
        prepare()
    elif sys.argv[1] == "verify":
        if len(sys.argv) < 3:
            raise SystemExit("verify needs the state produced by prepare")
        verify(sys.argv[2])
    else:
        raise SystemExit(f"unknown command {sys.argv[1]!r}")


if __name__ == "__main__":
    main()
