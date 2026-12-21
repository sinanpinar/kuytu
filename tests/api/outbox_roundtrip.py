"""The outbox dead-letter path, end to end: prepare → worker → dead → requeue → worker → settle.

Why a round trip instead of a pytest spec: dead-lettering is the worker's half. `dispatch_due` claims
a row, signs it, posts it, and spends the attempt budget; the API cannot be asked to do that, and the
test image carries no worker binary. `scripts/run-tests.sh` therefore runs the real
`kuytu-worker --once outbox_dispatch` between these phases (ADR-077).

The target is deliberately unreachable (`http://127.0.0.1:1/`): a connection refusal is immediate and
deterministic, needs no stub server, and `delivery_max_attempts=1` makes the first failure final. That
is what the phases assert — dead after one attempt, `pending` with a fresh budget after a requeue, and
dead again after the next run, which is the proof that the requeue really re-entered the queue.

    python /tests/outbox_roundtrip.py prepare           → state
    kuytu-worker --once outbox_dispatch
    python /tests/outbox_roundtrip.py dead '<state>'    → "dead <id>"
    python /tests/outbox_roundtrip.py requeue '<state>' → "requeued <id>"
    kuytu-worker --once outbox_dispatch
    python /tests/outbox_roundtrip.py settle '<state>'  → "ok <id>"

`settle` also restores the integration: the n8n secret is write-only, so it cannot be put back, and
leaving the provider enabled would aim a test secret at a real endpoint. The provider is left
**disabled** and `scripts/seed-test-stack.sh` copies the development row again.
"""

from __future__ import annotations

import json
import os
import sys
import uuid
from typing import Any

import httpx
from sqlalchemy import text

import support
from dbtools import create_session

API_URL = os.environ.get("API_BASE_URL") or os.environ.get("API_INTERNAL_URL", "http://api:8000")
ADMIN_EMAIL = os.environ["E2E_ADMIN_EMAIL"]
ADMIN_PASSWORD = os.environ["E2E_ADMIN_PASSWORD"]

# The integration's required fields and the unreachable targets live in `support`, so this script
# and the outbox specs cannot drift. `base_url` and `api_key` matter here: on a runner there is no
# development stack for `seed-test-stack.sh` to copy a configured row from, and an enabled n8n
# integration without them answers 422.
SECRET = f"e2e_outbox_{uuid.uuid4().hex[:12]}"


def _client() -> httpx.Client:
    return httpx.Client(base_url=API_URL, timeout=30.0)


def _admin_token(client: httpx.Client) -> str:
    response = support.request(
        client, "POST", "/api/v1/auth/login", json={"email": ADMIN_EMAIL, "password": ADMIN_PASSWORD}
    )
    if response.status_code != 200:
        raise SystemExit(f"admin login failed: {response.status_code} {response.text}")
    return response.json()["access_token"]


def _event(client: httpx.Client, admin: str, event_id: str) -> dict[str, Any]:
    response = support.request(
        client, "GET", "/api/v1/admin/outbox", token=admin, params={"limit": 100}
    )
    if response.status_code != 200:
        raise SystemExit(f"outbox read failed: {response.status_code} {response.text}")
    for item in response.json():
        if item["id"] == event_id:
            return item
    raise SystemExit(f"event {event_id} is not in the outbox")


def prepare() -> dict[str, Any]:
    """Queue one real event and aim the dispatcher at a dead port."""
    with _client() as client:
        admin = _admin_token(client)
        # The integration must be on **before** the submit: a disabled integration queues
        # nothing, which is the product rule (found by the first pipeline run).
        put = support.request(
            client,
            "PUT",
            "/api/v1/admin/integrations/n8n",
            token=admin,
            json={
                **support.N8N_TEST_SETTINGS,
                "enabled": True,
                "webhook_secret": SECRET,
                "delivery_max_attempts": 1,
                "delivery_timeout_seconds": 2,
            },
        )
        if put.status_code != 200:
            raise SystemExit(f"integration save failed: {put.status_code} {put.text}")

        author = support.register(client, prefix="e2e_outbox")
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

        # Aim our row at the front of the dispatcher's queue.
        #
        # `dispatch_due` claims `ORDER BY next_attempt_at ASC LIMIT 50`, so on a stack that already
        # holds another run's rows the new event can sit outside the first batch and the round trip
        # would fail with "expected 'dead', got 'pending'". The isolated stack solved that by
        # clearing the whole outbox first; a **shared** stack may not (ADR-105), so the row itself
        # is moved to the front instead. Every other queued event is left where it is.
        with create_session() as session:
            session.execute(
                text(
                    "UPDATE outbound_events SET next_attempt_at = '2000-01-01 00:00:00' "
                    "WHERE id = :id"
                ),
                {"id": event_id},
            )
            session.commit()

    return {"event_id": event_id, "story_id": story["id"], "token": author["token"]}


def dead(state: dict[str, Any]) -> None:
    """After one worker run the budget is spent and the row is dead, with a reason recorded."""
    with _client() as client:
        admin = _admin_token(client)
        event = _event(client, admin, state["event_id"])
        problems = [
            f"{name}: expected {expected!r}, got {event.get(name)!r}"
            for name, expected in (("status", "dead"), ("attempts", 1))
            if event.get(name) != expected
        ]
        if problems:
            raise SystemExit("; ".join(problems))
        if not (event.get("last_error") or "").strip():
            raise SystemExit("a dead event must record why it died")
    print(f"dead {state['event_id']}")


def requeue(state: dict[str, Any]) -> None:
    """The operator's switch: pending again, with the attempt budget reset."""
    with _client() as client:
        admin = _admin_token(client)
        response = support.request(
            client,
            "POST",
            f"/api/v1/admin/outbox/{state['event_id']}/requeue",
            token=admin,
        )
        if response.status_code != 200:
            raise SystemExit(f"requeue failed: {response.status_code} {response.text}")
        body = response.json()
        problems = [
            f"{name}: expected {expected!r}, got {body.get(name)!r}"
            for name, expected in (("status", "pending"), ("attempts", 0), ("last_error", None))
            if body.get(name) != expected
        ]
        if problems:
            raise SystemExit("; ".join(problems))
    print(f"requeued {state['event_id']}")



def settle(state: dict[str, Any]) -> None:
    """The second run spends the fresh budget: proof that the requeue re-entered the queue."""
    with _client() as client:
        admin = _admin_token(client)
        event = _event(client, admin, state["event_id"])
        if event["status"] != "dead" or event["attempts"] != 1:
            raise SystemExit(
                f"the requeued event did not run again: {event['status']} / {event['attempts']}"
            )

        # Disabled, not restored-to-enabled: the secret is write-only and a test value must not
        # point at a real endpoint.
        restored = support.request(
            client,
            "PUT",
            "/api/v1/admin/integrations/n8n",
            token=admin,
            json={"enabled": False, "delivery_max_attempts": 8, "delivery_timeout_seconds": 10},
        )
        if restored.status_code != 200:
            raise SystemExit(f"integration restore failed: {restored.status_code} {restored.text}")
    print(f"ok {state['event_id']}")


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        raise SystemExit("usage: outbox_roundtrip.py prepare | dead | requeue | settle [state]")
    phase = argv[1]
    if phase == "prepare":
        print(json.dumps(prepare()))
        return 0
    if len(argv) < 3:
        raise SystemExit(f"{phase} needs the state produced by prepare")
    state = json.loads(argv[2])
    {"dead": dead, "requeue": requeue, "settle": settle}[phase](state)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

