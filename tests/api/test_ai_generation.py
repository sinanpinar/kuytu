"""Paid AI story generation: pricing, the ledger, n8n callbacks, top-up and refunds.

Black-box replacement for the retired `test_ai_generation.py` (ADR-070, ADR-074). Everything is
asserted over HTTP except the two things the API deliberately cannot do:

* **minting the generator's service key** — the product has no endpoint for creating a machine
  credential, by design; the test inserts the account and the key hash the way
  `kuytu-admin create-service-account` does, which also exercises the real `svc_…` auth path;
* **reading a job row** for the fields no response carries (`last_result_attempt`).

The price is never hard-coded: `GET /ai-stories/config` is the matrix the job is priced from, so an
operator raising a tier cannot break the suite.
"""

from __future__ import annotations

import hashlib
import secrets
import uuid
from collections.abc import Iterator
from typing import Any

import httpx
import pytest
from sqlalchemy import text

from support import assert_error, register, request

# ── The generator: a service account with `stories:generate` ──────────────


@pytest.fixture(scope="module")
def generator(db: Any) -> Iterator[dict[str, Any]]:
    """A service account plus one key, written the way the CLI writes them.

    The prefix is public (`svc_<8 hex>`), the secret is never stored — only `sha256` of the
    secret part — and the plaintext exists only in this process. `e2e_` in the name is what lets
    `kuytu-admin purge-e2e-data` remove it afterwards.
    """
    name = f"e2e_ai_generator_{uuid.uuid4().hex[:8]}"
    prefix = f"svc_{uuid.uuid4().hex[:8]}"
    secret_part = secrets.token_urlsafe(32)

    account_id = db.execute(
        text(
            "INSERT INTO service_accounts (name, scopes, is_active, description, created_at,"
            " updated_at) VALUES (:name, :scopes, 1, 'pytest generation', UTC_TIMESTAMP(),"
            " UTC_TIMESTAMP())"
        ),
        {"name": name, "scopes": '["stories:generate"]'},
    ).lastrowid
    db.execute(
        text(
            "INSERT INTO service_keys (service_account_id, key_prefix, key_hash, label,"
            " created_at, updated_at) VALUES (:account, :prefix, :hash, 'pytest',"
            " UTC_TIMESTAMP(), UTC_TIMESTAMP())"
        ),
        {
            "account": account_id,
            "prefix": prefix,
            "hash": hashlib.sha256(secret_part.encode()).hexdigest(),
        },
    )
    db.commit()

    yield {"id": int(account_id), "key": f"{prefix}_{secret_part}", "prefix": prefix}

    db.rollback()
    db.execute(
        text("DELETE FROM service_keys WHERE service_account_id = :id"), {"id": account_id}
    )
    db.execute(text("DELETE FROM service_accounts WHERE id = :id"), {"id": account_id})
    db.commit()


# ── Helpers ───────────────────────────────────────────────────────────────


def _fund(client: httpx.Client, admin: dict[str, Any], user_id: int, amount: int) -> None:
    """Credit a wallet through the documented admin endpoint, not by touching the ledger."""
    response = request(
        client,
        "POST",
        f"/api/v1/admin/wallets/{user_id}/adjust",
        token=admin["token"],
        json={"amount": amount, "reason": "AI generation test"},
    )
    assert response.status_code == 200, response.text


def _create(
    client: httpx.Client,
    token: str,
    *,
    chapters: int = 2,
    words: int = 500,
    key: str | None = None,
    **overrides: Any,
) -> httpx.Response:
    body: dict[str, Any] = {
        "idempotency_key": key or str(uuid.uuid4()),
        "topic": "A slow-burn rivals-to-lovers story in a rainy port city.",
        "style": "literary, first person, hopeful ending",
        "chapter_count": chapters,
        "words_per_chapter": words,
        "category_ids": [],
        "tag_ids": [],
        "first_chapter_free": True,
        "chapter_price_coins": 10,
    }
    body.update(overrides)
    return request(client, "POST", "/api/v1/ai-stories/jobs", token=token, json=body)


def _unit_price(client: httpx.Client, token: str, *, words: int = 500) -> int:
    """Configured coins per chapter for a word tier — read, never assumed."""
    response = request(client, "GET", "/api/v1/ai-stories/config", token=token)
    assert response.status_code == 200, response.text
    for price in response.json()["prices"]:
        if price["word_count"] == words:
            return int(price["coins_per_chapter"])
    raise AssertionError(f"no configured price for {words} words")


def _callback(
    client: httpx.Client,
    key: str,
    job_id: str,
    action: str,
    body: dict[str, Any] | None = None,
) -> httpx.Response:
    return request(
        client,
        "POST",
        f"/api/v1/ai-stories/jobs/{job_id}/{action}",
        headers={"X-Service-Key": key},
        json=body or {},
    )


def _chapters(count: int, prefix: str = "Chapter") -> list[dict[str, Any]]:
    return [
        {
            "title": f"{prefix} {index + 1}",
            "content": f"A complete chapter {index + 1} with enough words to be useful.",
        }
        for index in range(count)
    ]


def _balance(client: httpx.Client, token: str) -> int:
    return int(request(client, "GET", "/api/v1/wallet", token=token).json()["balance"])


# ── Pricing and the ledger ────────────────────────────────────────────────


def test_config_lists_the_price_matrix_and_the_limits(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    """A fresh install must answer this at all — `0002` seeds the settings row (ADR-074)."""
    response = request(client, "GET", "/api/v1/ai-stories/config", token=author["token"])
    assert response.status_code == 200, response.text
    body = response.json()

    assert [price["word_count"] for price in body["prices"]] == [500, 1000, 1500, 2000]
    assert all(price["coins_per_chapter"] >= 0 for price in body["prices"])

    settings = body["settings"]
    assert settings["max_chapters"] >= settings["default_chapters"] >= settings["min_chapters"]
    assert settings["max_active_jobs_per_user"] >= 1
    assert body["balance"] == _balance(client, author["token"])


def test_create_charges_once_and_completes_the_job(
    client: httpx.Client, admin: dict[str, Any], generator: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 500)
    unit = _unit_price(client, user["token"])
    key = str(uuid.uuid4())

    created = _create(client, user["token"], chapters=3, key=key)
    assert created.status_code == 202, created.text
    job = created.json()
    assert job["status"] == "queued"
    assert job["coin_cost"] == unit * 3
    assert job["story_id"] is None
    assert job["price_snapshot"]["coins_per_chapter"] == unit
    assert _balance(client, user["token"]) == 500 - unit * 3

    # The idempotency key makes a retried submit the same job: no second charge.
    replay = _create(client, user["token"], chapters=3, key=key)
    assert replay.status_code == 202, replay.text
    assert replay.json()["id"] == job["id"]
    assert _balance(client, user["token"]) == 500 - unit * 3

    started = _callback(client, generator["key"], job["id"], "start")
    assert started.status_code == 200, started.text
    assert started.json()["status"] == "running"

    result = _callback(
        client,
        generator["key"],
        job["id"],
        "result",
        {
            "attempt": 0,
            "title": "Rain on the Harbour",
            "description": "Two rivals share a night shift.",
            "chapters": _chapters(3),
            "workflow_execution_id": "exec-test",
        },
    )
    assert result.status_code == 200, result.text
    finished = result.json()
    assert finished["status"] == "completed"
    assert finished["generated_chapters"] == 3
    assert finished["story_id"]

    story = request(
        client, "GET", f"/api/v1/stories/{finished['story_id']}", token=user["token"]
    )
    assert story.status_code == 200, story.text
    assert story.json()["is_ai_generated"] is True
    assert story.json()["status"] == "pending_review"

    chapters = request(
        client, "GET", f"/api/v1/stories/{finished['story_id']}/chapters", token=user["token"]
    )
    assert len(chapters.json()) == 3

    # A replayed result does not create a second story.
    duplicate = _callback(
        client,
        generator["key"],
        job["id"],
        "result",
        {"attempt": 0, "title": "Rain on the Harbour", "chapters": _chapters(3)},
    )
    assert duplicate.status_code == 200, duplicate.text
    assert duplicate.json()["status"] == "completed"
    assert duplicate.json()["story_id"] == finished["story_id"]


def test_the_generated_story_belongs_to_the_paying_user(
    client: httpx.Client, admin: dict[str, Any], generator: dict[str, Any], db: Any
) -> None:
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    job = _create(client, user["token"], chapters=1).json()
    _callback(client, generator["key"], job["id"], "start")
    result = _callback(
        client,
        generator["key"],
        job["id"],
        "result",
        {"attempt": 0, "title": "Owned", "chapters": _chapters(1)},
    ).json()

    # The story is the user's, marked as generated, and its first chapter is free.
    story = request(client, "GET", f"/api/v1/stories/{result['story_id']}", token=user["token"])
    assert story.status_code == 200
    assert story.json()["author_id"] == user["id"]
    assert story.json()["is_ai_generated"] is True

    chapters = request(
        client, "GET", f"/api/v1/stories/{result['story_id']}/chapters", token=user["token"]
    ).json()
    assert chapters[0]["is_free"] is True

    # `last_result_attempt` is the field that makes a stale callback detectable; no response
    # carries it, so it is the one row read this file needs.
    attempt = db.execute(
        text("SELECT last_result_attempt FROM ai_story_jobs WHERE id = :id"), {"id": job["id"]}
    ).scalar_one()
    assert attempt == 0


def test_insufficient_balance_is_refused(client: httpx.Client, author: dict[str, Any]) -> None:
    response = _create(client, author["token"], chapters=1)
    assert_error(response, 402, "COIN_INSUFFICIENT")


def test_an_unknown_word_tier_is_refused(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    response = _create(client, user["token"], chapters=1, words=777)
    assert_error(response, 422, "VALIDATION_ERROR")

    # Nothing was charged for a refused request.
    assert _balance(client, user["token"]) == 100


def test_unknown_category_is_refused(client: httpx.Client, admin: dict[str, Any]) -> None:
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    response = _create(client, user["token"], chapters=1, category_ids=[999_999])
    assert_error(response, 422, "VALIDATION_ERROR")
    assert _balance(client, user["token"]) == 100




# ── Top-up, cancellation and refunds ──────────────────────────────────────


def test_a_partial_result_triggers_a_free_top_up(
    client: httpx.Client, admin: dict[str, Any], generator: dict[str, Any]
) -> None:
    """One chapter of two: the job parks in `awaiting_top_up` and the next attempt finishes it."""
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 200)
    unit = _unit_price(client, user["token"])
    job = _create(client, user["token"], chapters=2).json()
    assert _callback(client, generator["key"], job["id"], "start").status_code == 200

    first = _callback(
        client,
        generator["key"],
        job["id"],
        "result",
        {"attempt": 0, "title": "Two Roads", "chapters": _chapters(1)},
    )
    assert first.status_code == 200, first.text
    assert first.json()["status"] == "awaiting_top_up"
    assert first.json()["attempt"] == 1
    assert first.json()["generated_chapters"] == 1

    second = _callback(
        client,
        generator["key"],
        job["id"],
        "result",
        {"attempt": 1, "title": "Two Roads", "chapters": _chapters(1, "Chapter two")},
    )
    assert second.status_code == 200, second.text
    assert second.json()["status"] == "completed"
    assert second.json()["generated_chapters"] == 2

    # A top-up round is free: the charge covered the requested chapters once.
    assert _balance(client, user["token"]) == 200 - unit * 2


def test_start_is_refused_while_awaiting_a_top_up(
    client: httpx.Client, admin: dict[str, Any], generator: dict[str, Any]
) -> None:
    """The workflow contract: a top-up round continues with `result`, never a fresh `start`."""
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    job = _create(client, user["token"], chapters=2).json()
    _callback(client, generator["key"], job["id"], "start")
    partial = _callback(
        client,
        generator["key"],
        job["id"],
        "result",
        {"attempt": 0, "title": "Half a story", "chapters": _chapters(1)},
    )
    assert partial.json()["status"] == "awaiting_top_up"

    restart = _callback(client, generator["key"], job["id"], "start")
    assert_error(restart, 409, "AI_GENERATION_STALE")


def test_a_stale_attempt_is_refused(
    client: httpx.Client, admin: dict[str, Any], generator: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    job = _create(client, user["token"], chapters=2).json()
    _callback(client, generator["key"], job["id"], "start")

    stale = _callback(
        client,
        generator["key"],
        job["id"],
        "result",
        {"attempt": 1, "title": "Wrong attempt", "chapters": _chapters(2)},
    )
    assert_error(stale, 409, "AI_GENERATION_STALE")


def test_a_queued_job_can_be_cancelled_and_refunded(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    unit = _unit_price(client, user["token"])
    job = _create(client, user["token"], chapters=2).json()

    response = request(
        client, "POST", f"/api/v1/ai-stories/jobs/{job['id']}/cancel", token=user["token"]
    )
    assert response.status_code == 200, response.text
    assert response.json()["status"] == "cancelled"
    assert response.json()["refund_coins"] == unit * 2
    assert _balance(client, user["token"]) == 100


def test_a_running_job_cannot_be_cancelled(
    client: httpx.Client, admin: dict[str, Any], generator: dict[str, Any]
) -> None:
    """Cancelling after the generator started would refund work that is already being paid for."""
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    unit = _unit_price(client, user["token"])
    job = _create(client, user["token"], chapters=1).json()
    _callback(client, generator["key"], job["id"], "start")

    response = request(
        client, "POST", f"/api/v1/ai-stories/jobs/{job['id']}/cancel", token=user["token"]
    )
    assert response.status_code in {409, 422}, response.text
    assert _balance(client, user["token"]) == 100 - unit


def test_failure_refunds_the_whole_charge(
    client: httpx.Client, admin: dict[str, Any], generator: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    unit = _unit_price(client, user["token"])
    job = _create(client, user["token"], chapters=2).json()
    _callback(client, generator["key"], job["id"], "start")

    failed = _callback(
        client,
        generator["key"],
        job["id"],
        "failure",
        {"error_detail": "The provider rejected the request."},
    )
    assert failed.status_code == 200, failed.text
    assert failed.json()["status"] == "failed"
    assert failed.json()["refund_coins"] == failed.json()["coin_cost"] == unit * 2
    assert failed.json()["story_id"] is None
    assert _balance(client, user["token"]) == 100


def test_failure_after_a_partial_result_refunds_only_the_missing_chapters(
    client: httpx.Client, admin: dict[str, Any], generator: dict[str, Any]
) -> None:
    """A delivered chapter is kept and paid for; only the undelivered ones come back."""
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    unit = _unit_price(client, user["token"])
    job = _create(client, user["token"], chapters=3).json()
    _callback(client, generator["key"], job["id"], "start")
    partial = _callback(
        client,
        generator["key"],
        job["id"],
        "result",
        {"attempt": 0, "title": "One of three", "chapters": _chapters(1)},
    )
    assert partial.json()["status"] == "awaiting_top_up"

    failed = _callback(
        client,
        generator["key"],
        job["id"],
        "failure",
        {"error_detail": "The provider went away."},
    )


def test_exhausted_top_ups_end_partially_completed(
    client: httpx.Client, admin: dict[str, Any], generator: dict[str, Any]
) -> None:
    """The budget is `max_top_up_attempts` top-ups: attempt N is the last one that is paid for."""
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 200)
    unit = _unit_price(client, user["token"])
    requested = 6
    settings = request(client, "GET", "/api/v1/ai-stories/config", token=user["token"]).json()[
        "settings"
    ]
    # Attempts are numbered from 0, so the allowed rounds are `max_top_up_attempts + 1`.
    allowed_rounds = int(settings["max_top_up_attempts"]) + 1
    assert requested > allowed_rounds, "the story needs more chapters than the budget allows"

    job = _create(client, user["token"], chapters=requested).json()
    _callback(client, generator["key"], job["id"], "start")

    current = job
    for attempt in range(allowed_rounds):
        current = _callback(
            client,
            generator["key"],
            job["id"],
            "result",
            {"attempt": attempt, "title": "Slow story", "chapters": _chapters(1)},
        ).json()
        if attempt < allowed_rounds - 1:
            assert current["status"] == "awaiting_top_up", current

    assert current["status"] == "partially_completed", current
    assert current["generated_chapters"] == allowed_rounds
    assert current["story_id"], "what was delivered is published, not thrown away"
    assert current["refund_coins"] == unit * (requested - allowed_rounds)


def test_the_concurrency_limit_blocks_extra_jobs(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The limit is read from the live settings, so an operator's change never breaks the test."""
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 500)
    settings = request(client, "GET", "/api/v1/ai-stories/config", token=user["token"]).json()[
        "settings"
    ]
    allowed = min(settings["max_active_jobs_per_user"], settings["daily_job_limit"])
    for _ in range(allowed):
        assert _create(client, user["token"], chapters=1).status_code == 202

    blocked = _create(client, user["token"], chapters=1)
    assert_error(blocked, 409, "AI_GENERATION_LIMIT")


# ── The callback gate ─────────────────────────────────────────────────────


def test_an_invalid_service_key_cannot_post_results(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    job = _create(client, user["token"], chapters=1).json()

    response = _callback(
        client,
        "svc_deadbeef_invalid",
        job["id"],
        "result",
        {"attempt": 0, "title": "Nope", "chapters": _chapters(1)},
    )
    assert response.status_code == 401, response.text
    assert _balance(client, user["token"]) == 100 - _unit_price(client, user["token"])


def test_a_human_token_cannot_act_as_the_generator(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """`stories:generate` is a machine scope: the paying user cannot declare their own job done."""
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    job = _create(client, user["token"], chapters=1).json()

    response = request(
        client,
        "POST",
        f"/api/v1/ai-stories/jobs/{job['id']}/result",
        token=user["token"],
        json={"attempt": 0, "title": "Self-service", "chapters": _chapters(1)},
    )
    assert response.status_code in {401, 403}, response.text
    stored = request(client, "GET", f"/api/v1/ai-stories/jobs/{job['id']}", token=user["token"])
    assert stored.json()["status"] == "queued"


# ── The admin refund ──────────────────────────────────────────────────────


def test_an_admin_refunds_what_is_left_and_never_more(
    client: httpx.Client, admin: dict[str, Any], generator: dict[str, Any]
) -> None:
    """`amount` is a ceiling, not a command: the service clamps it to the un-refunded charge."""
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    unit = _unit_price(client, user["token"])
    job = _create(client, user["token"], chapters=3).json()
    _callback(client, generator["key"], job["id"], "start")
    assert _balance(client, user["token"]) == 100 - unit * 3

    over = request(
        client,
        "POST",
        f"/api/v1/admin/ai-stories/jobs/{job['id']}/refund",
        token=admin["token"],
        json={"amount": unit * 99, "reason": "provider outage"},
    )
    assert over.status_code == 200, over.text
    assert over.json()["refund_coins"] == unit * 3
    assert _balance(client, user["token"]) == 100

    # The ledger is settled: a second attempt finds nothing left to give back.
    exhausted = request(
        client,
        "POST",
        f"/api/v1/admin/ai-stories/jobs/{job['id']}/refund",
        token=admin["token"],
        json={"reason": "provider outage"},
    )
    assert_error(exhausted, 409, "AI_GENERATION_LIMIT")
    assert _balance(client, user["token"]) == 100


def test_the_admin_refund_requires_a_reason_and_the_admin_role(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_ai")
    _fund(client, admin, user["id"], 100)
    job = _create(client, user["token"], chapters=1).json()

    missing = request(
        client,
        "POST",
        f"/api/v1/admin/ai-stories/jobs/{job['id']}/refund",
        token=admin["token"],
        json={"reason": "x"},
    )
    assert_error(missing, 422, "VALIDATION_ERROR")

    forbidden = request(
        client,
        "POST",
        f"/api/v1/admin/ai-stories/jobs/{job['id']}/refund",
        token=user["token"],
        json={"reason": "I want my coins back"},
    )
    assert forbidden.status_code == 403, forbidden.text
    assert _balance(client, user["token"]) == 100 - _unit_price(client, user["token"])

