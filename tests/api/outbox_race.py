"""Two dispatchers, one event: exactly one may deliver it (ADR-121).

`repo::outbox::claim_due` selects rows with `FOR UPDATE SKIP LOCKED` and then **commits without an
`UPDATE`**: the lock is released at the commit, the rows stay `pending`, and a second dispatcher
reads the same ones. The doc comment in `service::outbox` claimed the opposite, which is why nobody
looked.

The discriminator needs no receiver. Every dead-letter writes one `outbox_dead` audit row
(`service::outbox::dead_letter`), so "how many dispatchers delivered this event" is a row count in
`audit_log`. Two workers started together against a **black-hole** target must produce **one**.

The target is `192.0.2.1:9` — TEST-NET-1, reserved by RFC 5737, routed nowhere. A `127.0.0.1:1`
refusal is instantaneous and two instant failures can still miss each other; a black hole holds each
connection for the full `delivery_timeout_seconds`, which makes the overlap a property of the setup
instead of a hope.

    python /tests/outbox_race.py prepare            → state
    (two `kuytu-worker --once outbox_dispatch` started together)
    python /tests/outbox_race.py verify '<state>'   → "ok <id>"

Since ADR-145 the job lease (`run_job` takes a MySQL named lock) serialises the two `--once` runs:
one of them delivers, the other waits for the lock and then finds nothing due. The round trip now
proves the combined single-delivery guarantee end to end; the claim-level guard of ADR-121 (the
conditional `mark_*` statements) stays the second line of defence for a lost lock session.
"""

from __future__ import annotations

import json
import os
import sys
import time
from typing import Any

import httpx
from sqlalchemy import text

import support
from dbtools import create_session

API_URL = os.environ.get("API_BASE_URL") or os.environ.get("API_INTERNAL_URL", "http://api:8000")

# RFC 5737 TEST-NET-1: never routed, so a connection attempt hangs until the client's timeout.
BLACK_HOLE = "http://192.0.2.1:9/e2e-outbox"

# `RATE_LIMIT_LOGIN_PER_MINUTE` defaults to 5 per client IP. pytest drains that bucket (`/auth/login`
# is exercised on purpose, including the spec that asserts the 429), so this phase must wait for the
# window rather than fail: the suite is the reason the budget is gone, not this spec.
LOGIN_ATTEMPTS = 4

# How long `verify` waits for the row to leave `processing`. A delivery is bounded by
# `delivery_timeout_seconds` (2 s here), and any dispatcher — the two this script starts, or the
# stack's own scheduler — finishes inside that.
TERMINAL_TIMEOUT = 25


def _client() -> httpx.Client:
    return httpx.Client(base_url=API_URL, timeout=30.0)


def _admin_token(client: httpx.Client) -> str:
    for attempt in range(1, LOGIN_ATTEMPTS + 1):
        response = support.request(
            client,
            "POST",
            "/api/v1/auth/login",
            json={"email": support.ADMIN_EMAIL, "password": support.ADMIN_PASSWORD},
        )
        if response.status_code == 200:
            return response.json()["access_token"]
        if response.status_code != 429 or attempt == LOGIN_ATTEMPTS:
            raise SystemExit(f"admin login failed: {response.status_code} {response.text}")
        # The API sends `Retry-After`; the window is 60 s, so this is bounded and cannot loop.
        wait = float(response.headers.get("retry-after") or 20)
        print(f"login rate limited, waiting {wait:.0f}s", flush=True)
        time.sleep(min(wait, 60))
    raise SystemExit("admin login failed: the rate limit never cleared")


def prepare() -> dict[str, Any]:
    """Enable automation against a black hole and queue exactly one event."""
    with _client() as client:
        admin = _admin_token(client)
        saved = support.request(
            client,
            "PUT",
            "/api/v1/admin/integrations/n8n",
            token=admin,
            json={
                **support.N8N_TEST_SETTINGS,
                "webhook_urls": {route: BLACK_HOLE for route in support.N8N_ROUTES},
                "enabled": True,
                "delivery_max_attempts": 1,
                "delivery_timeout_seconds": 2,
            },
        )
        if saved.status_code != 200:
            raise SystemExit(f"integration save failed: {saved.status_code} {saved.text}")

        author = support.register(client, prefix="e2e_outboxrace")
        story = support.create_story(client, author["token"])
        support.create_chapter(client, author["token"], story["id"])
        support.submit_story(client, author["token"], story["id"])

        listed = support.request(
            client,
            "GET",
            "/api/v1/admin/outbox",
            token=admin,
            params={"event_type": "story.submitted", "limit": 100},
        )
        if listed.status_code != 200:
            raise SystemExit(f"outbox read failed: {listed.status_code} {listed.text}")
        matches = [
            item
            for item in listed.json()
            if (item.get("target") or {}).get("story_id") == story["id"]
        ]
        if len(matches) != 1:
            raise SystemExit(f"expected one story.submitted event, saw {len(matches)}")
        event_id = matches[0]["id"]

        # Put this row at the front of every dispatcher's batch, so the two runs cannot miss it.
        with create_session() as session:
            session.execute(
                text(
                    "UPDATE outbound_events SET next_attempt_at = '2000-01-01 00:00:00' "
                    "WHERE id = :id"
                ),
                {"id": event_id},
            )
            session.commit()

    return {"event_id": event_id, "story_id": story["id"]}



def verify(state: dict[str, Any]) -> None:
    """One delivered attempt, one dead-letter, one audit row.

    The row is read only once it reached a terminal state. `wait` covers the two dispatchers this
    script starts, but the stack's own scheduler is a third one and may be holding the row in
    `processing` for the whole `delivery_timeout_seconds` when the workers finish — reading then
    reports "0 attempts, status processing", which looks like a missing delivery and is just a
    delivery still in flight.
    """
    event_id = state["event_id"]
    deadline = time.monotonic() + TERMINAL_TIMEOUT
    while True:
        with create_session() as session:
            status, attempts = session.execute(
                text("SELECT status, attempts FROM outbound_events WHERE id = :id"),
                {"id": event_id},
            ).one()
        if status != "processing" or time.monotonic() >= deadline:
            break
        time.sleep(1)

    with create_session() as session:
        dead_letters = session.execute(
            text(
                "SELECT COUNT(*) FROM audit_log WHERE action = 'outbox_dead' "
                "AND JSON_UNQUOTE(JSON_EXTRACT(details, '$.event_id')) = :id"
            ),
            {"id": event_id},
        ).scalar_one()

    problems = []
    if dead_letters != 1:
        problems.append(
            f"outbox_dead rows for {event_id}: expected 1 (one delivery), got {dead_letters} "
            "— two dispatchers claimed the same event"
        )
    if status != "dead":
        problems.append(f"status: expected 'dead', got {status!r}")
    if attempts != 1:
        problems.append(f"attempts: expected 1, got {attempts!r}")
    if problems:
        raise SystemExit("; ".join(problems))

    # Leave automation off: a test secret must not aim at a real endpoint.
    with _client() as client:
        admin = _admin_token(client)
        restored = support.request(
            client,
            "PUT",
            "/api/v1/admin/integrations/n8n",
            token=admin,
            json={"enabled": False, "delivery_max_attempts": 8, "delivery_timeout_seconds": 10},
        )
        if restored.status_code != 200:
            raise SystemExit(f"integration restore failed: {restored.status_code} {restored.text}")
    print(f"ok {event_id}")


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        raise SystemExit("usage: outbox_race.py prepare | verify '<state>'")
    phase = argv[1]
    if phase == "prepare":
        print(json.dumps(prepare()))
        return 0
    if len(argv) < 3:
        raise SystemExit(f"{phase} needs the state produced by prepare")
    if phase != "verify":
        raise SystemExit(f"unknown phase {phase!r}")
    verify(json.loads(argv[2]))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

