"""Money moves in one transaction, and a stored charge is never lost (B-90).

The audit reproduced the loss end to end: a reader paid 50 coins, the `chapter_unlocks` row was
lost between two transactions, and every retry answered `already_unlocked: true` while the chapter
still refused to open. What is pinned here:

1. the charge and everything it buys (purchase row, author earning, notification) are **one
   commit** — an insert that fails after the debit moves no coins at all;
2. a replay **rebuilds** a missing purchase row or a missing earning from the ledger row, so a
   customer who was charged can always read and an author always gets their share;
3. a tip has the same shape: the sender's debit, the tip row, the author's credit and the earning
   commit together, so a sender is never charged for a tip the author did not receive.

The failure is injected with a trigger rather than by renaming a table: DDL on a table the API
holds a prepared statement for can poison that connection, a trigger cannot.
"""

from __future__ import annotations

import uuid
from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from typing import Any

import httpx
from sqlalchemy import text
from support import (
    assert_error,
    create_chapter,
    create_story,
    register,
    request,
    submit_story,
)
from dbtools import create_session

#: What the paid chapter costs, and what the reader is funded with.
PRICE = 50
FUNDING = 100

#: The trigger that makes every notification insert fail (the failing step of a purchase).
BLOCK_TRIGGER = "e2e_block_notifications"


def _paid_chapter(client: httpx.Client, author_token: str, admin_token: str) -> dict[str, Any]:
    """A published story with one paid chapter."""
    story = create_story(client, author_token)
    chapter = create_chapter(
        client,
        author_token,
        story["id"],
        title="The paid one",
        content="PAID-BODY-MARKER the text a reader has to buy before reading it.",
        is_free=False,
        price_coins=PRICE,
    )
    submit_story(client, author_token, story["id"])
    approved = request(
        client,
        "POST",
        f"/api/v1/moderation/queue/{story['id']}/approve",
        token=admin_token,
    )
    assert approved.status_code == 200, approved.text
    return {"story": story, "chapter": chapter}


def _fund(client: httpx.Client, token: str, coins: int = FUNDING) -> None:
    response = request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=token,
        json={"coins": coins, "idempotency_key": uuid.uuid4().hex},
    )
    assert response.status_code == 201, response.text


def _unlock(client: httpx.Client, story_id: int, chapter_id: int, token: str) -> httpx.Response:
    return request(
        client,
        "POST",
        f"/api/v1/stories/{story_id}/chapters/{chapter_id}/unlock",
        token=token,
    )


def _read(client: httpx.Client, story_id: int, chapter_id: int, token: str) -> httpx.Response:
    return request(
        client,
        "GET",
        f"/api/v1/stories/{story_id}/chapters/{chapter_id}",
        token=token,
    )


def _balance(client: httpx.Client, token: str) -> int:
    response = request(client, "GET", "/api/v1/wallet", token=token)
    assert response.status_code == 200, response.text
    return response.json()["balance"]


def _scalar(sql: str, **params: Any) -> Any:
    with create_session() as session:
        return session.execute(text(sql), params).scalar_one()


def _row(sql: str, **params: Any) -> Any:
    with create_session() as session:
        return session.execute(text(sql), params).one()


def _execute(sql: str, **params: Any) -> int:
    with create_session() as session:
        result = session.execute(text(sql), params)
        session.commit()
        return result.rowcount


@contextmanager
def notifications_blocked() -> Iterator[None]:
    """Make every `notifications` insert fail while the block is active."""
    with create_session() as session:
        session.execute(text(f"DROP TRIGGER IF EXISTS {BLOCK_TRIGGER}"))
        session.execute(
            text(
                f"CREATE TRIGGER {BLOCK_TRIGGER} BEFORE INSERT ON notifications "
                "FOR EACH ROW SIGNAL SQLSTATE '45000' "
                "SET MESSAGE_TEXT = 'e2e: notifications are blocked'"
            )
        )
        session.commit()
    try:
        yield
    finally:
        with create_session() as session:
            session.execute(text(f"DROP TRIGGER IF EXISTS {BLOCK_TRIGGER}"))
            session.commit()



def test_a_lost_unlock_row_is_repaired_on_retry(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """The audit's reproduction: charged, locked, and the retry says "already unlocked"."""
    fixture = _paid_chapter(client, author["token"], admin["token"])
    story_id = fixture["story"]["id"]
    chapter_id = fixture["chapter"]["id"]

    reader = register(client, prefix="e2e_lost_unlock")
    _fund(client, reader["token"])

    first = _unlock(client, story_id, chapter_id, reader["token"])
    assert first.status_code == 200, first.text
    assert first.json()["already_unlocked"] is False
    assert first.json()["price_paid"] == PRICE
    assert first.json()["balance"] == FUNDING - PRICE
    assert _read(client, story_id, chapter_id, reader["token"]).status_code == 200

    # The crash: the purchase row disappears, the ledger keeps the charge.
    removed = _execute(
        "DELETE FROM chapter_unlocks WHERE user_id = :user AND chapter_id = :chapter",
        user=reader["id"],
        chapter=chapter_id,
    )
    assert removed == 1
    assert_error(_read(client, story_id, chapter_id, reader["token"]), 402, "CHAPTER_LOCKED")

    retry = _unlock(client, story_id, chapter_id, reader["token"])
    assert retry.status_code == 200, retry.text
    assert retry.json()["already_unlocked"] is True
    assert retry.json()["price_paid"] == PRICE
    # The repair must not charge a second time.
    assert retry.json()["balance"] == FUNDING - PRICE
    assert _read(client, story_id, chapter_id, reader["token"]).status_code == 200

    restored = _row(
        "SELECT price_at_time FROM chapter_unlocks "
        "WHERE user_id = :user AND chapter_id = :chapter",
        user=reader["id"],
        chapter=chapter_id,
    )
    assert restored[0] == PRICE
    assert (
        _scalar(
            "SELECT COUNT(*) FROM coin_transactions WHERE user_id = :user AND type = 'unlock'",
            user=reader["id"],
        )
        == 1
    )
    assert _balance(client, reader["token"]) == FUNDING - PRICE


def test_a_lost_author_earning_is_repaired_on_retry(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """The other half of the same crash: the reader has access, the author lost their share."""
    fixture = _paid_chapter(client, author["token"], admin["token"])
    story_id = fixture["story"]["id"]
    chapter_id = fixture["chapter"]["id"]

    reader = register(client, prefix="e2e_lost_earning")
    _fund(client, reader["token"])
    assert _unlock(client, story_id, chapter_id, reader["token"]).status_code == 200

    unlock_id = _scalar(
        "SELECT id FROM chapter_unlocks WHERE user_id = :user AND chapter_id = :chapter",
        user=reader["id"],
        chapter=chapter_id,
    )
    share = _scalar(
        "SELECT amount FROM author_earnings WHERE source = 'unlock' AND source_id = :id",
        id=unlock_id,
    )
    assert share > 0, "the settings give the author a share of an unlock"

    removed = _execute(
        "DELETE FROM author_earnings WHERE source = 'unlock' AND source_id = :id", id=unlock_id
    )
    assert removed == 1

    again = _unlock(client, story_id, chapter_id, reader["token"])
    assert again.status_code == 200, again.text
    assert again.json()["already_unlocked"] is True

    assert (
        _scalar(
            "SELECT amount FROM author_earnings WHERE source = 'unlock' AND source_id = :id",
            id=unlock_id,
        )
        == share
    )
    # A second retry repairs nothing twice.
    assert _unlock(client, story_id, chapter_id, reader["token"]).status_code == 200
    assert (
        _scalar(
            "SELECT COUNT(*) FROM author_earnings WHERE source = 'unlock' AND source_id = :id",
            id=unlock_id,
        )
        == 1
    )


def test_concurrent_unlocks_charge_once(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """Four clicks at once: one charge, one purchase row, and every answer says "unlocked".

    The wallet row lock serialises the account's money writes and the key is re-checked after it,
    so the losers of the race read the winner's ledger row instead of hitting the unique index.
    """
    fixture = _paid_chapter(client, author["token"], admin["token"])
    story_id = fixture["story"]["id"]
    chapter_id = fixture["chapter"]["id"]

    reader = register(client, prefix="e2e_concurrent")
    _fund(client, reader["token"])

    with ThreadPoolExecutor(max_workers=4) as pool:
        responses = list(
            pool.map(
                lambda _: _unlock(client, story_id, chapter_id, reader["token"]),
                range(4),
            )
        )

    assert [response.status_code for response in responses] == [200, 200, 200, 200], [
        response.text for response in responses
    ]
    assert _balance(client, reader["token"]) == FUNDING - PRICE
    assert (
        _scalar(
            "SELECT COUNT(*) FROM coin_transactions WHERE user_id = :user AND type = 'unlock'",
            user=reader["id"],
        )
        == 1
    )
    assert (
        _scalar(
            "SELECT COUNT(*) FROM chapter_unlocks WHERE user_id = :user AND chapter_id = :chapter",
            user=reader["id"],
            chapter=chapter_id,
        )
        == 1
    )
    assert _read(client, story_id, chapter_id, reader["token"]).status_code == 200



def test_a_failing_notification_rolls_the_purchase_back(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """The charge, the purchase row and the notification are one commit — or none of them."""
    fixture = _paid_chapter(client, author["token"], admin["token"])
    story_id = fixture["story"]["id"]
    chapter_id = fixture["chapter"]["id"]

    reader = register(client, prefix="e2e_rollback")
    _fund(client, reader["token"])

    with notifications_blocked():
        failed = _unlock(client, story_id, chapter_id, reader["token"])
    assert_error(failed, 500, "INTERNAL_ERROR")

    assert _balance(client, reader["token"]) == FUNDING
    assert (
        _scalar(
            "SELECT COUNT(*) FROM chapter_unlocks WHERE user_id = :user AND chapter_id = :chapter",
            user=reader["id"],
            chapter=chapter_id,
        )
        == 0
    )
    assert (
        _scalar(
            "SELECT COUNT(*) FROM coin_transactions WHERE user_id = :user AND type = 'unlock'",
            user=reader["id"],
        )
        == 0
    )

    # The same click now succeeds, and it charges exactly once.
    retried = _unlock(client, story_id, chapter_id, reader["token"])
    assert retried.status_code == 200, retried.text
    assert retried.json()["already_unlocked"] is False
    assert retried.json()["balance"] == FUNDING - PRICE
    assert _read(client, story_id, chapter_id, reader["token"]).status_code == 200


def test_a_failing_notification_rolls_the_tip_back(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """A tip writes both wallets, the tip row and the earning in one commit."""
    # A published story is what makes the author eligible to receive a tip.
    _paid_chapter(client, author["token"], admin["token"])
    fan = register(client, prefix="e2e_tip_rollback")
    _fund(client, fan["token"])
    author_before = _balance(client, author["token"])

    key = uuid.uuid4().hex
    amount = 30
    payload = {"amount": amount, "idempotency_key": key}

    with notifications_blocked():
        failed = request(
            client,
            "POST",
            f"/api/v1/authors/{author['id']}/tip",
            token=fan["token"],
            json=payload,
        )
    assert_error(failed, 500, "INTERNAL_ERROR")

    assert _balance(client, fan["token"]) == FUNDING
    assert _balance(client, author["token"]) == author_before
    assert (
        _scalar(
            "SELECT COUNT(*) FROM tips WHERE from_user_id = :fan AND to_user_id = :author",
            fan=fan["id"],
            author=author["id"],
        )
        == 0
    )
    assert (
        _scalar(
            "SELECT COUNT(*) FROM coin_transactions "
            "WHERE user_id = :fan AND type = 'tip' AND amount < 0",
            fan=fan["id"],
        )
        == 0
    )

    sent = request(
        client, "POST", f"/api/v1/authors/{author['id']}/tip", token=fan["token"], json=payload
    )
    assert sent.status_code == 201, sent.text
    net = sent.json()["net_amount"]
    assert net > 0
    assert sent.json()["balance"] == FUNDING - amount
    assert _balance(client, author["token"]) == author_before + net
    assert (
        _scalar(
            "SELECT COUNT(*) FROM tips WHERE from_user_id = :fan AND to_user_id = :author",
            fan=fan["id"],
            author=author["id"],
        )
        == 1
    )


def test_a_replayed_tip_charges_and_credits_once(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """A second click with the same key answers the same tip; the ledger moves once."""
    _paid_chapter(client, author["token"], admin["token"])
    fan = register(client, prefix="e2e_tip_replay")
    _fund(client, fan["token"])
    author_before = _balance(client, author["token"])

    key = uuid.uuid4().hex
    amount = 25
    payload = {"amount": amount, "idempotency_key": key}
    first = request(
        client, "POST", f"/api/v1/authors/{author['id']}/tip", token=fan["token"], json=payload
    )
    assert first.status_code == 201, first.text
    net = first.json()["net_amount"]

    replay = request(
        client, "POST", f"/api/v1/authors/{author['id']}/tip", token=fan["token"], json=payload
    )
    assert replay.status_code == 201, replay.text
    assert replay.json()["id"] == first.json()["id"]
    assert replay.json()["net_amount"] == net
    assert replay.json()["balance"] == FUNDING - amount

    assert _balance(client, author["token"]) == author_before + net
    assert (
        _scalar(
            "SELECT COUNT(*) FROM coin_transactions WHERE user_id = :author AND type = 'tip' "
            "AND reference_type = 'tip' AND reference_id = :tip",
            author=author["id"],
            tip=first.json()["id"],
        )
        == 1
    )



# ── Subscriptions: the charge and the period share one commit (B-94, ADR-102) ──────────────────

#: A plan priced so one purchase is affordable and two are not, which makes a double charge visible.
PLAN_PRICE = 120
SUB_FUNDING = 300


def _plan(client: httpx.Client, admin_token: str, price: int = PLAN_PRICE) -> dict[str, Any]:
    response = request(
        client,
        "POST",
        "/api/v1/admin/subscription-plans",
        token=admin_token,
        json={"name": f"e2e_b94_{uuid.uuid4().hex[:10]}", "price": price, "duration_days": 30},
    )
    assert response.status_code == 201, response.text
    return response.json()


def _subscribe(
    client: httpx.Client, token: str, plan_id: int, key: str
) -> httpx.Response:
    return request(
        client,
        "POST",
        "/api/v1/subscriptions",
        token=token,
        json={"plan_id": plan_id, "idempotency_key": key},
    )


def _periods(user_id: int) -> int:
    return _scalar(
        "SELECT COUNT(*) FROM user_subscriptions WHERE user_id = :user", user=user_id
    )


def _subscription_charges(user_id: int) -> int:
    return _scalar(
        "SELECT COUNT(*) FROM coin_transactions WHERE user_id = :user AND type = 'subscription'",
        user=user_id,
    )


def test_a_failing_notification_rolls_the_subscription_back(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The debit, the period and the notification are one commit — or none of them."""
    plan = _plan(client, admin["token"])
    reader = register(client, prefix="e2e_sub_rollback")
    _fund(client, reader["token"], SUB_FUNDING)

    with notifications_blocked():
        failed = _subscribe(client, reader["token"], plan["id"], uuid.uuid4().hex)
    assert_error(failed, 500, "INTERNAL_ERROR")

    assert _balance(client, reader["token"]) == SUB_FUNDING
    assert _periods(reader["id"]) == 0
    assert _subscription_charges(reader["id"]) == 0

    # The same click now succeeds and charges exactly once.
    retried = _subscribe(client, reader["token"], plan["id"], uuid.uuid4().hex)
    assert retried.status_code == 201, retried.text
    assert retried.json()["replayed"] is False
    assert retried.json()["balance"] == SUB_FUNDING - PLAN_PRICE
    assert _periods(reader["id"]) == 1
    assert _subscription_charges(reader["id"]) == 1


def test_two_parallel_subscription_purchases_charge_once(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """Four clicks with one key: one debit, one period, and every answer is a success."""
    plan = _plan(client, admin["token"])
    reader = register(client, prefix="e2e_sub_parallel")
    _fund(client, reader["token"], SUB_FUNDING)
    key = uuid.uuid4().hex

    with ThreadPoolExecutor(max_workers=4) as pool:
        responses = list(
            pool.map(lambda _: _subscribe(client, reader["token"], plan["id"], key), range(4))
        )

    assert [response.status_code for response in responses] == [201, 201, 201, 201], [
        response.text for response in responses
    ]
    assert _balance(client, reader["token"]) == SUB_FUNDING - PLAN_PRICE
    assert _subscription_charges(reader["id"]) == 1
    assert _periods(reader["id"]) == 1


def test_a_charged_subscription_without_its_period_is_reported(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A lost period is refused, not papered over with a neighbour's period (ADR-102 §4).

    The ledger records the price and the plan, not the period's shape (start vs extend, end date),
    so a repair would be a guess. The rule is the strongest thing the ledger can prove: the period
    the replay answers with must belong to the plan the charge names. Here the purchased period is
    deleted while an **older, different plan's** period stays behind — the latest row — and the
    retry must refuse rather than report that one as this purchase's result.

    Before ADR-102 the same sequence answered `200 replayed: true` with the other plan's period.
    """
    older_plan = _plan(client, admin["token"])
    plan = _plan(client, admin["token"])
    reader = register(client, prefix="e2e_sub_lost_period")
    _fund(client, reader["token"], SUB_FUNDING)

    # A period from another plan, dated in the past so it can never be the purchased one.
    assert _execute(
        "INSERT INTO user_subscriptions (user_id, plan_id, status, current_period_start, "
        "current_period_end, cancel_at_period_end, auto_renew, created_at, updated_at) "
        "VALUES (:user, :plan, 'expired', '2020-01-01 00:00:00', '2021-01-01 00:00:00', 0, 0, "
        "NOW(), NOW())",
        user=reader["id"],
        plan=older_plan["id"],
    ) == 1

    key = uuid.uuid4().hex
    first = _subscribe(client, reader["token"], plan["id"], key)
    assert first.status_code == 201, first.text
    assert first.json()["balance"] == SUB_FUNDING - PLAN_PRICE

    # The crash: the period this purchase bought disappears, the ledger keeps the charge.
    assert _execute(
        "DELETE FROM user_subscriptions WHERE user_id = :user AND plan_id = :plan",
        user=reader["id"],
        plan=plan["id"],
    ) == 1

    replay = _subscribe(client, reader["token"], plan["id"], key)
    assert_error(replay, 409, "IDEMPOTENCY_CONFLICT")

    # Nothing was invented: the other plan's period is still the only row, the charge happened once,
    # and the balance did not move again.
    assert _periods(reader["id"]) == 1
    assert _scalar(
        "SELECT plan_id FROM user_subscriptions WHERE user_id = :user", user=reader["id"]
    ) == older_plan["id"]
    assert _subscription_charges(reader["id"]) == 1
    assert _balance(client, reader["token"]) == SUB_FUNDING - PLAN_PRICE

