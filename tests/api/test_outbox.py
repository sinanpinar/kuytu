"""The outbox: what a committed write emits, what a refused one does not, and the operator's requeue.

Black-box replacement for `test_automation_outbox.py` (3 specs, retired in ADR-070). The delivery
half — attempts, backoff, dead-letter — belongs to the worker and is proven by
`tests/api/outbox_roundtrip.py`, which runs the real binary against a stub this process serves. This
file covers what is visible over HTTP, plus the one row read the API cannot give: an event's payload
names its story, and the target fields are what the admin list exposes.
"""

from __future__ import annotations

import uuid
from collections.abc import Iterator
from typing import Any

import httpx
import pytest
from sqlalchemy import text

from support import (
    N8N_TEST_SETTINGS,
    assert_error,
    create_chapter,
    create_story,
    request,
    submit_chapter,
    submit_story,
)



@pytest.fixture(scope="module", autouse=True)
def n8n_enabled(client: httpx.Client, admin: dict[str, Any]) -> Iterator[None]:
    """A submission only queues an event while the automation integration is enabled.

    That is the product rule, not a test detail: with n8n switched off nothing is queued for it. The
    suite therefore turns it on with unreachable targets and leaves it **off** afterwards — a test
    secret must not point at a real endpoint (ADR-076, ADR-077).
    """
    saved = request(client, "GET", "/api/v1/admin/integrations", token=admin["token"])
    assert saved.status_code == 200, saved.text

    put = request(
        client,
        "PUT",
        "/api/v1/admin/integrations/n8n",
        token=admin["token"],
        json={
            **N8N_TEST_SETTINGS,
            "enabled": True,
            "delivery_max_attempts": 8,
            "delivery_timeout_seconds": 2,
        },
    )
    assert put.status_code == 200, put.text
    assert put.json()["enabled"] is True

    yield

    request(
        client,
        "PUT",
        "/api/v1/admin/integrations/n8n",
        token=admin["token"],
        json={"enabled": False, "delivery_max_attempts": 8, "delivery_timeout_seconds": 10},
    )


def _outbox(
    client: httpx.Client, admin: dict[str, Any], **params: Any
) -> list[dict[str, Any]]:
    response = request(
        client, "GET", "/api/v1/admin/outbox", token=admin["token"], params=params
    )
    assert response.status_code == 200, response.text
    return response.json()


def _for_story(events: list[dict[str, Any]], story_id: int) -> list[dict[str, Any]]:
    return [
        event
        for event in events
        if (event.get("target") or {}).get("story_id") == story_id
        or (event.get("target") or {}).get("chapter_id") == story_id
    ]


def test_a_submission_queues_one_signed_event_for_its_story(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])

    events = _for_story(
        _outbox(client, admin, event_type="story.submitted", limit=100), story["id"]
    )
    assert len(events) == 1, events
    event = events[0]
    assert event["status"] in {"pending", "failed", "delivered"}, event
    assert event["type"] == "story.submitted"
    assert event["target"]["submission_revision"] >= 1
    # Nothing secret travels in the console payload: the body is an envelope, not a credential.
    assert "webhook" not in str(event.get("last_error") or "").lower()


def test_a_refused_write_emits_nothing(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """A transaction that rolled back leaves no event: the outbox row is written by the same commit."""
    story = create_story(client, author["token"])
    before = len(_for_story(_outbox(client, admin, event_type="story.submitted", limit=100), story["id"]))

    # No chapter yet, so the submission is refused.
    refused = request(client, "POST", f"/api/v1/stories/{story['id']}/submit", token=author["token"])
    assert_error(refused, 422, "VALIDATION_ERROR")

    after = _for_story(_outbox(client, admin, event_type="story.submitted", limit=100), story["id"])
    assert len(after) == before == 0


def test_the_list_filters_by_status_and_type_and_refuses_a_bad_status(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])

    pending = _outbox(client, admin, status="pending", limit=100)
    assert all(event["status"] == "pending" for event in pending)

    typed = _outbox(client, admin, event_type="story.submitted", limit=100)
    assert all(event["type"] == "story.submitted" for event in typed)
    assert _for_story(typed, story["id"])

    assert_error(
        request(
            client, "GET", "/api/v1/admin/outbox", token=admin["token"], params={"status": "zombie"}
        ),
        422,
        "VALIDATION_ERROR",
    )


def _walk_outbox(
    client: httpx.Client, admin: dict[str, Any], **params: Any
) -> tuple[int, int]:
    """Rows over every page of one filter, plus the total it announces.

    A single page cannot be assumed to hold everything a filter matches: this suite shares a
    database with earlier runs, so `story.submitted` can be longer than one page while CI's fresh
    database is not. Walking is what makes body and header comparable *without* weakening the
    assertion — the header has to be exactly the number of rows across all pages (ADR-130).
    """
    page_size = 100
    rows = 0
    skip = 0
    while True:
        response = request(
            client,
            "GET",
            "/api/v1/admin/outbox",
            token=admin["token"],
            params={**params, "skip": skip, "limit": page_size},
        )
        assert response.status_code == 200, response.text
        total = int(response.headers["x-total-count"])
        items = response.json()
        rows += len(items)
        if len(items) < page_size:
            return rows, total
        skip += page_size


def test_the_list_reports_the_filtered_total_in_a_header(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """`X-Total-Count` counts the same filters the body obeys, so a page can say "1–50 of N"."""
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])

    everything = request(client, "GET", "/api/v1/admin/outbox", token=admin["token"], params={"limit": 1})
    assert everything.status_code == 200, everything.text
    total_all = int(everything.headers["x-total-count"])
    assert total_all >= 1
    assert len(everything.json()) == 1  # the header is independent of the page size

    rows, total_typed = _walk_outbox(client, admin, event_type="story.submitted")
    assert total_typed >= 1
    # Every page walked, body length and header must agree.
    assert total_typed == rows

    # The same invariant for a second filter combination, whatever it finds.
    rows, total_dead = _walk_outbox(client, admin, status="dead")
    assert total_dead == rows


def test_the_status_payload_lists_the_wire_vocabulary_and_the_dead_window(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The console's filter list and health counters come from one place: `/automation/status`."""
    response = request(client, "GET", "/api/v1/admin/automation/status", token=admin["token"])
    assert response.status_code == 200, response.text
    body = response.json()

    # The five event types the backend can emit, in the documented order.
    assert body["event_types"] == [
        "story.submitted",
        "chapter.submitted",
        "report.created",
        "user.report_threshold",
        "story.generation_requested",
    ]

    outbox = body["outbox"]
    # `dead` is cumulative and `dead_24h` is the window the panel alarms on; a window can never
    # hold more than the total.
    assert isinstance(outbox["dead"], int)
    assert isinstance(outbox["dead_24h"], int)
    assert 0 <= outbox["dead_24h"] <= outbox["dead"]


def test_requeue_recovers_a_claim_stuck_in_processing(
    client: httpx.Client,
    author: dict[str, Any],
    admin: dict[str, Any],
    db: Any,
) -> None:
    """A dispatcher that died holds a row nothing else can move; the operator's requeue frees it.

    `processing` is new (ADR-121) and it is the one status `claim_due` never selects: a claim whose
    process died would sit there for ever. Two things had to be true for the console to be able to
    help, and the first one was false when this spec was written — the router validated `status`
    against a hand-written list of four, so `?status=processing` answered `422` and the new counter
    linked to a refused request.

    The lease is deliberately set an hour into the **future**, not into the past (ADR-130).

    An expired lease is self-healing: `dispatch_due` calls `reclaim_expired` before every claim, and
    the worker runs that job every fifteen seconds, so a row left with `next_attempt_at <= NOW()`
    in `processing` is returned to `failed` and then claimed and re-attempted by a live process. This
    spec failed on CI exactly that way — `[]` instead of one row, 377 others green — because the gap
    between `db.commit()` and the HTTP read is the only window it needs. A future lease is the state
    that genuinely needs a human: `reclaim_expired` cannot see it (`next_attempt_at <= NOW()` is
    false) and `claim_due` will not select it (`status IN ('pending','failed')` is false), so it
    stays `processing` until somebody acts. That is what the console button is for.
    """
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])
    event = _for_story(
        _outbox(client, admin, event_type="story.submitted", limit=100), story["id"]
    )[0]

    # What a dispatcher that died mid-delivery leaves behind, with a lease no automatic path can
    # reclaim. A past lease would race the worker; see the docstring.
    db.execute(
        text(
            "UPDATE outbound_events SET status = 'processing',"
            " next_attempt_at = UTC_TIMESTAMP() + INTERVAL 1 HOUR WHERE id = :id"
        ),
        {"id": event["id"]},
    )
    db.commit()

    # The console can filter for it — the filter and the check constraint are the same set.
    stuck = [
        item
        for item in _outbox(client, admin, status="processing", limit=100)
        if item["id"] == event["id"]
    ]
    assert len(stuck) == 1, stuck
    # And the health panel counts it, which is how a stuck claim becomes visible at all.
    status_payload = request(client, "GET", "/api/v1/admin/automation/status", token=admin["token"])
    assert status_payload.status_code == 200, status_payload.text
    assert status_payload.json()["outbox"]["processing"] >= 1

    requeued = request(
        client, "POST", f"/api/v1/admin/outbox/{event['id']}/requeue", token=admin["token"]
    )
    assert requeued.status_code == 200, requeued.text
    assert requeued.json()["status"] == "pending"
    assert requeued.json()["attempts"] == 0, "the budget is reset, it is not a resumed claim"


def test_requeue_refuses_an_event_that_never_failed(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """`pending`/`delivered` are not failures; the endpoint says so instead of resetting them."""
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])
    event = _for_story(
        _outbox(client, admin, event_type="story.submitted", limit=100), story["id"]
    )[0]

    response = request(
        client, "POST", f"/api/v1/admin/outbox/{event['id']}/requeue", token=admin["token"]
    )
    assert_error(response, 404, "NOT_FOUND")


def test_requeue_resets_a_dead_event_and_is_admin_only(
    client: httpx.Client,
    author: dict[str, Any],
    admin: dict[str, Any],
    moderator: dict[str, Any],
    db: Any,
) -> None:
    """A dead row is the operator's manual switch: pending again, with a fresh attempt budget.

    The row is put into `dead` directly because the transition that produces one needs the worker;
    `outbox_roundtrip.py` proves that path against a stub. What is asserted here is the endpoint's
    own contract: which statuses it accepts, what it resets, and who may call it.
    """
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])
    event = _for_story(
        _outbox(client, admin, event_type="story.submitted", limit=100), story["id"]
    )[0]

    # An unknown id is a 404, not a silent success.
    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/admin/outbox/{uuid.uuid4().hex}/requeue",
            token=admin["token"],
        ),
        404,
        "NOT_FOUND",
    )

    # A spent event: dead, with the attempt budget used up and the reason recorded.
    db.execute(
        text(
            "UPDATE outbound_events SET status = 'dead', attempts = 8, last_error = 'HTTP 500',"
            " next_attempt_at = UTC_TIMESTAMP() WHERE id = :id"
        ),
        {"id": event["id"]},
    )
    db.commit()

    dead = next(
        item
        for item in _outbox(client, admin, status="dead", limit=100)
        if item["id"] == event["id"]
    )
    assert dead["attempts"] == 8

    requeued = request(
        client, "POST", f"/api/v1/admin/outbox/{event['id']}/requeue", token=admin["token"]
    )
    assert requeued.status_code == 200, requeued.text
    body = requeued.json()
    assert body["status"] == "pending"
    assert body["attempts"] == 0, "a requeue is a fresh budget, not a continuation"
    assert body["last_error"] is None
    assert body["delivered_at"] is None

    # The reset is durable: the console reads the row back as queued again, not as dead. The
    # worker may already have spent one attempt, so both queued states are accepted.
    listed = _for_story(_outbox(client, admin, limit=100), story["id"])
    assert [item["id"] for item in listed] == [event["id"]], "one row, not a copy"
    assert listed[0]["status"] in {"pending", "failed", "processing"}, listed[0]
    assert listed[0]["status"] != "dead"

    # A moderator may not touch the queue.
    assert_error(
        request(
            client, "POST", f"/api/v1/admin/outbox/{event['id']}/requeue", token=moderator["token"]
        ),
        403,
        "FORBIDDEN",
    )

    # An unknown id is a 404, not a silent success.
    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/admin/outbox/{uuid.uuid4().hex}/requeue",
            token=admin["token"],
        ),
        404,
        "NOT_FOUND",
    )


def test_chapter_submitted_is_queued_only_once_the_story_is_published(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """A chapter of an unpublished story queues nothing; one of a published story does (ADR-146).

    The backend reviews a chapter on its own only once its story is `published` — `review::
    resolve_target` answers `409 "A chapter is reviewed on its own only once its story is
    published"` otherwise, and an unpublished story is reviewed as a whole by `story.submitted`.
    Queueing the event for such a chapter only buys a model call on a review the API refuses.
    After the story is published, a new chapter submitted on its own DOES queue the event.
    """
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"])

    submitted = submit_chapter(client, author["token"], story["id"], chapter["id"])
    assert submitted["status"] == "pending_review"

    queued = _for_story(
        _outbox(client, admin, event_type="chapter.submitted", limit=100), story["id"]
    )
    assert queued == [], queued

    # Publish the story — it is reviewed as a whole, its chapters publish with it (ADR-146).
    submit_story(client, author["token"], story["id"])
    approved = request(
        client,
        "POST",
        f"/api/v1/moderation/queue/{story['id']}/approve",
        token=admin["token"],
    )
    assert approved.status_code == 200, approved.text
    assert approved.json()["status"] == "published"

    # A chapter added after approval and submitted on its own does queue the event.
    added = create_chapter(client, author["token"], story["id"])
    submit_chapter(client, author["token"], story["id"], added["id"])

    queued = _for_story(
        _outbox(client, admin, event_type="chapter.submitted", limit=100), story["id"]
    )
    assert len(queued) == 1, queued
    event = queued[0]
    assert event["type"] == "chapter.submitted"
    assert event["target"]["story_id"] == story["id"]
    assert event["target"]["chapter_id"] == added["id"]
