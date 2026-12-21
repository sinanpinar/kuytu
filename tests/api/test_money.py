"""Wallets, chapter unlocks, tips, earnings, payouts, orders, webhooks and subscriptions."""

from __future__ import annotations

import hashlib
import hmac
import json
import os
import uuid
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
    unique,
)
from dbtools import create_session

WEBHOOK_SECRET = os.environ["WEBHOOK_SECRET"]


def _sign(payload: bytes) -> str:
    """Same HMAC the provider uses: hex HMAC-SHA256 over the raw body with `WEBHOOK_SECRET`.

    Written out here instead of imported from the backend: the signature is a frozen wire format
    (ADR-060), so reproducing it in the test is what proves the server still accepts the bytes a
    real provider would sign.
    """
    return hmac.new(WEBHOOK_SECRET.encode(), payload, hashlib.sha256).hexdigest()


def _deliver(
    client: httpx.Client, body: dict[str, Any], signature: str | None = None
) -> httpx.Response:
    raw = json.dumps(body).encode()
    headers = {"content-type": "application/json"}
    headers["X-Webhook-Signature"] = signature if signature is not None else _sign(raw)
    return client.post("/api/v1/webhooks/mock", content=raw, headers=headers)


def test_wallet_starts_empty(client: httpx.Client) -> None:
    user = register(client)
    response = request(client, "GET", "/api/v1/wallet", token=user["token"])
    assert response.status_code == 200, response.text
    assert response.json()["balance"] == 0
    assert response.json()["transactions"] == []


def test_mock_purchase_credits_coins_once(client: httpx.Client) -> None:
    user = register(client)
    key = uuid.uuid4().hex
    first = request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=user["token"],
        json={"coins": 250, "idempotency_key": key},
    )
    assert first.status_code == 201, first.text
    assert first.json()["balance"] == 250
    assert first.json()["replayed"] is False

    replay = request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=user["token"],
        json={"coins": 250, "idempotency_key": key},
    )
    assert replay.status_code == 201
    assert replay.json()["replayed"] is True
    assert replay.json()["balance"] == 250

    assert_error(
        request(client, "GET", "/api/v1/wallet"), 401, "UNAUTHORIZED"
    )
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/wallet/purchase",
            token=user["token"],
            json={"coins": 0, "idempotency_key": uuid.uuid4().hex},
        ),
        422,
        "VALIDATION_ERROR",
    )


def test_paid_chapter_requires_an_unlock(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    chapter = create_chapter(
        client, author["token"], story["id"], is_free=False, price_coins=50
    )
    submit_story(client, author["token"], story["id"])
    request(
        client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", token=admin["token"]
    )

    reader = register(client, prefix="e2e_buyer")
    locked = request(
        client, "GET", f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}"
    )
    assert_error(locked, 402, "CHAPTER_LOCKED")

    poor = request(
        client,
        "POST",
        f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}/unlock",
        token=reader["token"],
    )
    assert_error(poor, 402, "COIN_INSUFFICIENT")

    request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=reader["token"],
        json={"coins": 100, "idempotency_key": uuid.uuid4().hex},
    )
    unlocked = request(
        client,
        "POST",
        f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}/unlock",
        token=reader["token"],
    )
    assert unlocked.status_code == 200, unlocked.text
    assert unlocked.json()["already_unlocked"] is False
    assert unlocked.json()["price_paid"] == 50
    assert unlocked.json()["balance"] == 50

    again = request(
        client,
        "POST",
        f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}/unlock",
        token=reader["token"],
    )
    assert again.status_code == 200
    assert again.json()["already_unlocked"] is True

    readable = request(
        client,
        "GET",
        f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}",
        token=reader["token"],
    )
    assert readable.status_code == 200

    # The author always reads their own paid chapter.
    own = request(
        client,
        "GET",
        f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}",
        token=author["token"],
    )
    assert own.status_code == 200


def test_tip_config_is_public(client: httpx.Client) -> None:
    """The tip form reads its bounds without a session, like the AI config endpoint."""
    response = request(client, "GET", "/api/v1/tips/config")
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["minimum"] >= 1
    assert body["maximum"] >= body["minimum"]
    assert 0 <= body["platform_fee_percent"] <= 100


def test_tip_endpoint_is_rate_limited(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    """A tip moves real balance, so the bucket is bounded (rules §9)."""
    fan = register(client, prefix="e2e_tiplimit")
    request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=fan["token"],
        json={"coins": 100, "idempotency_key": uuid.uuid4().hex},
    )

    limited = None
    for attempt in range(40):
        response = request(
            client,
            "POST",
            f"/api/v1/authors/{author['id']}/tip",
            token=fan["token"],
            json={"amount": 1, "idempotency_key": f"limit-{uuid.uuid4().hex[:12]}-{attempt}"},
        )
        if response.status_code == 429:
            limited = response
            break

    assert limited is not None, "the tip bucket never rejected a burst"
    assert limited.headers.get("retry-after")


def test_tipping_an_author(client: httpx.Client, author: dict[str, Any]) -> None:
    # Only authors with a published story can receive tips (the service enforces it).
    fan = register(client, prefix="e2e_tipper")
    request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=fan["token"],
        json={"coins": 100, "idempotency_key": uuid.uuid4().hex},
    )

    tip = request(
        client,
        "POST",
        f"/api/v1/authors/{author['id']}/tip",
        token=fan["token"],
        json={"amount": 30, "message": "Thanks for the story!"},
    )
    assert tip.status_code == 201, tip.text
    assert tip.json()["platform_fee"] >= 0
    assert tip.json()["balance"] == 70

    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/authors/{fan['id']}/tip",
            token=fan["token"],
            json={"amount": 10},
        ),
        422,
        "VALIDATION_ERROR",
    )
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/authors/999999999/tip",
            token=fan["token"],
            json={"amount": 10},
        ),
        404,
        "NOT_FOUND",
    )
    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/authors/{author['id']}/tip",
            token=fan["token"],
            json={"amount": 100_000},
        ),
        422,
        "VALIDATION_ERROR",
    )

def test_earnings_and_payouts(
    client: httpx.Client, admin: dict[str, Any], author: dict[str, Any]
) -> None:
    summary = request(client, "GET", "/api/v1/authors/me/earnings", token=author["token"])
    assert summary.status_code == 200, summary.text
    assert summary.json()["minimum_payout_coins"] > 0

    too_small = request(
        client,
        "POST",
        "/api/v1/authors/me/payout-request",
        token=author["token"],
        json={"amount": 1, "payment_method": "bank_transfer"},
    )
    assert too_small.status_code in {403, 422}, too_small.text

    assert_error(
        request(client, "GET", "/api/v1/authors/me/payout-requests"), 401, "UNAUTHORIZED"
    )
    assert_error(
        request(client, "GET", "/api/v1/admin/payout-requests", token=author["token"]),
        403,
        "FORBIDDEN",
    )

    admin_list = request(client, "GET", "/api/v1/admin/payout-requests", token=admin["token"])
    assert admin_list.status_code == 200


def test_admin_can_adjust_a_wallet(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_adjust")
    credited = request(
        client,
        "POST",
        f"/api/v1/admin/wallets/{user['id']}/adjust",
        token=admin["token"],
        json={"amount": 500, "reason": "Goodwill credit"},
    )
    assert credited.status_code == 200, credited.text
    assert credited.json()["balance_after"] == 500

    debited = request(
        client,
        "POST",
        f"/api/v1/admin/wallets/{user['id']}/adjust",
        token=admin["token"],
        json={"amount": -200, "reason": "Correction"},
    )
    assert debited.status_code == 200, debited.text
    assert debited.json()["balance_after"] == 300

    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/admin/wallets/{user['id']}/adjust",
            token=admin["token"],
            json={"amount": 0, "reason": "Nothing"},
        ),
        422,
        "VALIDATION_ERROR",
    )
    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/admin/wallets/{user['id']}/adjust",
            token=user["token"],
            json={"amount": 10, "reason": "Self service"},
        ),
        403,
        "FORBIDDEN",
    )


def test_subscription_plans_are_admin_managed(
    client: httpx.Client, admin: dict[str, Any], reader: dict[str, Any]
) -> None:
    name = unique("e2e_plan")
    payload = {
        "name": name,
        "description": "Test plan",
        "price": 250,
        "duration_days": 30,
        "benefits": {"no_ads": True},
    }
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/admin/subscription-plans",
            token=reader["token"],
            json=payload,
        ),
        403,
        "FORBIDDEN",
    )

    created = request(
        client, "POST", "/api/v1/admin/subscription-plans", token=admin["token"], json=payload
    )
    assert created.status_code == 201, created.text
    plan_id = created.json()["id"]

    public = request(client, "GET", "/api/v1/subscription-plans", params={"limit": 50})
    assert plan_id in {plan["id"] for plan in public.json()}

    updated = request(
        client,
        "PATCH",
        f"/api/v1/admin/subscription-plans/{plan_id}",
        token=admin["token"],
        json={"is_active": False, "price": 300},
    )
    assert updated.status_code == 200, updated.text
    assert updated.json()["is_active"] is False
    assert updated.json()["price"] == 300

    hidden = request(client, "GET", "/api/v1/subscription-plans", params={"limit": 50})
    assert plan_id not in {plan["id"] for plan in hidden.json()}


def test_order_webhook_flow_credits_coins(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_order")
    order = request(
        client,
        "POST",
        "/api/v1/orders",
        token=user["token"],
        json={
            "order_type": "coin_purchase",
            "coins": 500,
            "idempotency_key": uuid.uuid4().hex,
        },
    )
    assert order.status_code == 201, order.text
    body = order.json()
    order_id = body["order"]["id"]
    assert body["order"]["status"] == "pending"
    assert body["checkout_url"].startswith("http")

    # A webhook without a valid signature never touches the order.
    assert_error(
        _deliver(
            client,
            {"id": uuid.uuid4().hex, "type": "payment.succeeded", "data": {"order_id": order_id}},
            signature="not-a-signature",
        ),
        401,
        "UNAUTHORIZED",
    )

    event = {
        "id": uuid.uuid4().hex,
        "type": "payment.succeeded",
        "data": {"order_id": order_id, "payment_id": "pay_e2e_1"},
    }
    delivered = _deliver(client, event)
    assert delivered.status_code == 200, delivered.text
    assert delivered.json()["status"] == "processed"
    assert delivered.json()["order_id"] == order_id

    # A replayed event is acknowledged but not processed twice.
    replay = _deliver(client, event)
    assert replay.status_code == 200
    assert replay.json()["duplicate"] is True

    wallet = request(client, "GET", "/api/v1/wallet", token=user["token"])
    assert wallet.json()["balance"] == 500

    paid = request(client, "GET", f"/api/v1/orders/{order_id}", token=user["token"])
    assert paid.json()["status"] == "paid"
    assert paid.json()["paid_at"] is not None

    # Somebody else's order is invisible (404, not 403).
    other = register(client, prefix="e2e_nosy")
    assert_error(
        request(client, "GET", f"/api/v1/orders/{order_id}", token=other["token"]),
        404,
        "NOT_FOUND",
    )

    mine = request(client, "GET", "/api/v1/orders", token=user["token"])
    assert order_id in {item["id"] for item in mine.json()}

    admin_orders = request(
        client, "GET", "/api/v1/admin/orders", params={"user_id": user["id"]}, token=admin["token"]
    )
    assert order_id in {item["id"] for item in admin_orders.json()}


def test_admin_refund_reverses_a_paid_order(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    user = register(client, prefix="e2e_refund")
    order = request(
        client,
        "POST",
        "/api/v1/orders",
        token=user["token"],
        json={"order_type": "coin_purchase", "coins": 200, "idempotency_key": uuid.uuid4().hex},
    ).json()
    order_id = order["order"]["id"]

    assert_error(
        request(client, "POST", f"/api/v1/admin/orders/{order_id}/refund", token=admin["token"]),
        409,
        "ORDER_NOT_PAID",
    )

    _deliver(
        client,
        {"id": uuid.uuid4().hex, "type": "payment.succeeded", "data": {"order_id": order_id}},
    )
    refunded = request(
        client, "POST", f"/api/v1/admin/orders/{order_id}/refund", token=admin["token"]
    )
    assert refunded.status_code == 200, refunded.text
    assert refunded.json()["status"] == "refunded"

    wallet = request(client, "GET", "/api/v1/wallet", token=user["token"])
    assert wallet.json()["balance"] == 0


def test_subscription_lifecycle(client: httpx.Client, admin: dict[str, Any]) -> None:
    plan = request(
        client,
        "POST",
        "/api/v1/admin/subscription-plans",
        token=admin["token"],
        json={
            "name": unique("e2e_sub_plan"),
            "price": 120,
            "duration_days": 30,
        },
    ).json()

    user = register(client, prefix="e2e_sub")
    empty = request(client, "GET", "/api/v1/subscriptions/me", token=user["token"])
    assert empty.status_code == 200
    assert empty.json() is None

    # Without enough coins nothing is charged and no period starts.
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/subscriptions",
            token=user["token"],
            json={"plan_id": plan["id"], "idempotency_key": uuid.uuid4().hex},
        ),
        402,
        "COIN_INSUFFICIENT",
    )
    assert request(client, "GET", "/api/v1/subscriptions/me", token=user["token"]).json() is None

    request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=user["token"],
        json={"coins": 300, "idempotency_key": uuid.uuid4().hex},
    )

    key = uuid.uuid4().hex
    purchase = request(
        client,
        "POST",
        "/api/v1/subscriptions",
        token=user["token"],
        json={"plan_id": plan["id"], "idempotency_key": key},
    )
    assert purchase.status_code == 201, purchase.text
    purchased = purchase.json()
    assert purchased["coins_spent"] == 120
    assert purchased["balance"] == 180
    assert purchased["replayed"] is False

    subscription = purchased["subscription"]
    assert subscription["status"] == "active"
    assert subscription["plan_id"] == plan["id"]
    assert subscription["auto_renew"] is False

    # The same key is a replay: no second charge and no second period.
    replay = request(
        client,
        "POST",
        "/api/v1/subscriptions",
        token=user["token"],
        json={"plan_id": plan["id"], "idempotency_key": key},
    )
    assert replay.status_code == 201, replay.text
    assert replay.json()["replayed"] is True
    assert replay.json()["coins_spent"] == 0
    assert replay.json()["balance"] == 180
    assert replay.json()["subscription"]["id"] == subscription["id"]
    assert replay.json()["subscription"]["current_period_end"] == subscription["current_period_end"]

    wallet = request(client, "GET", "/api/v1/wallet", token=user["token"]).json()
    assert wallet["balance"] == 180
    assert any(
        entry["type"] == "subscription" and entry["amount"] == -120
        for entry in wallet["transactions"]
    )

    # A renewal extends the same period from its current end and debits the plan again.
    renewed = request(
        client,
        "POST",
        "/api/v1/subscriptions/me/renew",
        token=user["token"],
        json={"idempotency_key": uuid.uuid4().hex},
    )
    assert renewed.status_code == 201, renewed.text
    assert renewed.json()["subscription"]["id"] == subscription["id"]
    assert renewed.json()["balance"] == 60
    assert (
        renewed.json()["subscription"]["current_period_end"]
        > subscription["current_period_end"]
    )

    cancelled = request(
        client,
        "PATCH",
        f"/api/v1/subscriptions/{subscription['id']}/cancel",
        token=user["token"],
    )
    assert cancelled.status_code == 200, cancelled.text
    assert cancelled.json()["cancel_at_period_end"] is True

    other = register(client, prefix="e2e_sub_other")
    assert_error(
        request(
            client,
            "PATCH",
            f"/api/v1/subscriptions/{subscription['id']}/cancel",
            token=other["token"],
        ),
        404,
        "NOT_FOUND",
    )


def test_provider_orders_cannot_buy_a_subscription(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """Plans are charged from the coin balance, so a provider order for one is refused."""
    user = register(client, prefix="e2e_plan_order")
    plan = request(
        client,
        "POST",
        "/api/v1/admin/subscription-plans",
        token=admin["token"],
        json={"name": unique("e2e_coin_plan"), "price": 120, "duration_days": 30},
    )
    assert plan.status_code == 201, plan.text

    refused = request(
        client,
        "POST",
        "/api/v1/orders",
        token=user["token"],
        json={
            "order_type": "subscription",
            "plan_id": plan.json()["id"],
            "idempotency_key": uuid.uuid4().hex,
        },
    )
    assert_error(refused, 422, "VALIDATION_ERROR")


def test_a_manual_decision_keeps_the_operators_note(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """F-102: a `note` sent with a manual approve/reject is persisted, not dropped.

    The endpoints accepted no body, so a client that sent one got `200` and the note vanished — the
    operator believed they had recorded why they overrode the provider. The note belongs on the
    order (`payment_note`, 500 characters) **and** in the audit entry, because the order's field can
    be overwritten later while the audit trail is append-only.

    Both halves are exercised: a reject on a fresh order (still `created`) and an approve on one the
    provider reported as failed (money can arrive after a failure).
    """
    user = register(client, prefix="e2e_decision_note")

    def new_order() -> int:
        created = request(
            client,
            "POST",
            "/api/v1/orders",
            token=user["token"],
            json={
                "order_type": "coin_purchase",
                "coins": 200,
                "idempotency_key": uuid.uuid4().hex,
            },
        )
        assert created.status_code == 201, created.text
        return created.json()["order"]["id"]

    note = "Chargeback risk on the card; asked the customer for proof of payment."

    rejected = request(
        client,
        "POST",
        f"/api/v1/admin/orders/{new_order()}/reject",
        token=admin["token"],
        json={"note": note},
    )
    assert rejected.status_code == 200, rejected.text
    assert rejected.json()["status"] == "failed"
    assert rejected.json()["payment_note"] == note

    failed_order = new_order()
    _deliver(
        client,
        {"id": uuid.uuid4().hex, "type": "payment.failed", "data": {"order_id": failed_order}},
    )
    approval_note = "The transfer landed late; matched it by hand against the bank statement."
    approved = request(
        client,
        "POST",
        f"/api/v1/admin/orders/{failed_order}/approve",
        token=admin["token"],
        json={"note": approval_note},
    )
    assert approved.status_code == 200, approved.text
    assert approved.json()["status"] == "paid"
    assert approved.json()["payment_note"] == approval_note

    # The audit trail keeps the note even if the order's field is overwritten later.
    with create_session() as session:
        rows = session.execute(
            text(
                "SELECT action, CAST(details AS CHAR) AS details FROM audit_log "
                "WHERE target_type = 'order' AND target_id = :id ORDER BY id"
            ),
            {"id": failed_order},
        ).all()
    stored = {row.action: json.loads(row.details) for row in rows}
    assert stored["order_manual_approve"]["note"] == approval_note

    # An empty body still works: the endpoints stay callable exactly as before.
    plain = request(
        client,
        "POST",
        f"/api/v1/admin/orders/{new_order()}/reject",
        token=admin["token"],
    )
    assert plain.status_code == 200, plain.text
    assert plain.json()["payment_note"] == "Rejected manually by an admin."


def test_a_markup_note_is_refused_rather_than_stored(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A note is user content, so it goes through the sanitizer and a refusal names the field."""
    user = register(client, prefix="e2e_decision_markup")
    created = request(
        client,
        "POST",
        "/api/v1/orders",
        token=user["token"],
        json={"order_type": "coin_purchase", "coins": 200, "idempotency_key": uuid.uuid4().hex},
    )
    assert created.status_code == 201, created.text
    order_id = created.json()["order"]["id"]
    before = created.json()["order"]["status"]

    refused = request(
        client,
        "POST",
        f"/api/v1/admin/orders/{order_id}/reject",
        token=admin["token"],
        json={"note": "<script>alert(1)</script>"},
    )
    assert_error(refused, 422, "VALIDATION_ERROR")
    assert refused.json()["error"]["field"] == "note"

    # The order is untouched: a refused request must not have decided anything.
    listed = request(
        client,
        "GET",
        "/api/v1/admin/orders",
        params={"user_id": user["id"]},
        token=admin["token"],
    )
    assert listed.status_code == 200, listed.text
    after = {item["id"]: item for item in listed.json()}[order_id]
    assert after["status"] == before
    assert after["payment_note"] is None


# ── The admin order filters (ADR-111) ─────────────────────────────────────
#
# `payment_flag` and `order_type` were declared in the contract and then dropped on the floor:
# `list_orders` matched neither key, so every value answered the *unfiltered* list with a `200` —
# an operator-facing filter that is trusted and does nothing. Four of the five flags come from
# columns the webhook already writes; `late` comes from `orders.late_payment`, which `mark_paid`
# sets when it settles an order that had already expired.


def _new_order(client: httpx.Client, token: str, coins: int = 100) -> int:
    """One pending coin order, created through the documented checkout."""
    created = request(
        client,
        "POST",
        "/api/v1/orders",
        token=token,
        json={"order_type": "coin_purchase", "coins": coins, "idempotency_key": uuid.uuid4().hex},
    )
    assert created.status_code == 201, created.text
    return int(created.json()["order"]["id"])


def _set_order_state(order_id: int, **columns: Any) -> None:
    """Write the settlement state the webhook would have written.

    The flags are *derived*, so reaching each one through its own provider conversation would
    couple this spec to five different callback shapes. The columns are the contract between the
    webhook and the filter, and that is what this pins.
    """
    assignments = ", ".join(f"{name} = :{name}" for name in columns)
    with create_session() as session:
        session.execute(
            text(f"UPDATE orders SET {assignments} WHERE id = :id"),
            {**columns, "id": order_id},
        )
        session.commit()


def _filtered_ids(client: httpx.Client, admin: dict[str, Any], **params: Any) -> set[int]:
    response = request(client, "GET", "/api/v1/admin/orders", params=params, token=admin["token"])
    assert response.status_code == 200, response.text
    return {int(item["id"]) for item in response.json()}


def test_admin_order_payment_flags_select_the_matching_rows(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """Every one of the five flags narrows the list, and only to the rows in that state."""
    user = register(client, prefix="e2e_flags")
    underpaid = _new_order(client, user["token"])
    overpaid = _new_order(client, user["token"])
    late = _new_order(client, user["token"])
    review = _new_order(client, user["token"])
    refund = _new_order(client, user["token"])
    _new_order(client, user["token"])  # the control: no flag at all

    _set_order_state(underpaid, status="failed", provider_status="partial")
    _set_order_state(overpaid, status="paid", provider_status="overpaid")
    _set_order_state(late, status="paid", late_payment=1)
    _set_order_state(review, status="failed", requires_review=1)
    _set_order_state(refund, status="refunded", manual_refund_required=1)

    expected = {
        "underpaid": underpaid,
        "overpaid": overpaid,
        "late": late,
        "review": review,
        "manual_refund": refund,
    }
    assert len(_filtered_ids(client, admin, user_id=user["id"])) == 6
    for flag, order_id in expected.items():
        selected = _filtered_ids(client, admin, payment_flag=flag, user_id=user["id"])
        assert selected == {order_id}, f"payment_flag={flag} selected {selected}"

    # A flag composes with the other filters instead of replacing them: each pair below answers
    # exactly one row, and the contradictory pair answers none.
    assert _filtered_ids(client, admin, payment_flag="late", status="paid", user_id=user["id"]) == {
        late
    }
    assert _filtered_ids(
        client, admin, payment_flag="overpaid", status="paid", user_id=user["id"]
    ) == {overpaid}
    assert (
        _filtered_ids(client, admin, payment_flag="late", status="failed", user_id=user["id"])
        == set()
    )


def test_an_unknown_payment_flag_is_refused(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A closed set is checked: a typo must not answer "no problems found"."""
    refused = request(
        client,
        "GET",
        "/api/v1/admin/orders",
        params={"payment_flag": "turbo"},
        token=admin["token"],
    )
    assert_error(refused, 422, "VALIDATION_ERROR")
    assert refused.json()["error"]["field"] == "payment_flag"
    assert "underpaid" in refused.json()["error"]["message"]


def test_admin_orders_filter_by_order_type(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """`order_type` is the other half of the same contract, and it filters too."""
    user = register(client, prefix="e2e_types")
    coin_order = _new_order(client, user["token"])
    plan_order = _new_order(client, user["token"])
    # The checkout only creates `coin_purchase` rows; a subscription order is written by the
    # payment path, so the column is set here to prove the filter reads it.
    _set_order_state(plan_order, order_type="subscription")

    coin = _filtered_ids(client, admin, order_type="coin_purchase", user_id=user["id"])
    assert coin == {coin_order}
    plans = _filtered_ids(client, admin, order_type="subscription", user_id=user["id"])
    assert plans == {plan_order}

    refused = request(
        client,
        "GET",
        "/api/v1/admin/orders",
        params={"order_type": "refund"},
        token=admin["token"],
    )
    assert_error(refused, 422, "VALIDATION_ERROR")
    assert refused.json()["error"]["field"] == "order_type"


def test_a_cleared_order_filter_means_no_filter(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A `<select>` with an "all" option submits `payment_flag=`; that is "no filter", not a 422."""
    user = register(client, prefix="e2e_cleared")
    first = _new_order(client, user["token"])
    second = _new_order(client, user["token"])

    cleared = _filtered_ids(client, admin, payment_flag="", order_type="", user_id=user["id"])
    assert cleared == {first, second}


# ── The admin order page needs a total to page honestly (ADR-115) ─────────
#
# `/admin/orders` answers a plain array (the frozen contract), so the number of matches travels in
# `X-Total-Count`, exactly like the report lists (ADR-114). Without it a page can only guess, and a
# `limit: 50` with no `skip` can never reach row 51 — which is the state this ADR fixes.


def test_the_admin_order_page_reports_its_total(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """`X-Total-Count` counts the filtered set, not the rows on this page."""
    user = register(client, prefix="e2e_ordertotal")
    ids = {_new_order(client, user["token"]) for _ in range(3)}

    page = request(
        client, "GET", "/api/v1/admin/orders", params={"user_id": user["id"]}, token=admin["token"]
    )
    assert page.status_code == 200, page.text
    assert page.headers["x-total-count"].isdigit(), page.headers
    assert int(page.headers["x-total-count"]) == 3
    assert {item["id"] for item in page.json()} == ids

    # A one-row page still reports all three: that is the whole point of the header.
    narrow = request(
        client,
        "GET",
        "/api/v1/admin/orders",
        params={"user_id": user["id"], "limit": 1},
        token=admin["token"],
    )
    assert narrow.status_code == 200, narrow.text
    assert len(narrow.json()) == 1
    assert int(narrow.headers["x-total-count"]) == 3


def test_the_admin_order_total_is_the_same_on_every_page(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """`skip` moves the rows and leaves the total alone — that is what makes a pager honest."""
    user = register(client, prefix="e2e_orderpage")
    ids = {_new_order(client, user["token"]) for _ in range(3)}

    def page(skip: int) -> httpx.Response:
        return request(
            client,
            "GET",
            "/api/v1/admin/orders",
            params={"user_id": user["id"], "limit": 1, "skip": skip},
            token=admin["token"],
        )

    first, second = page(0), page(1)
    assert first.status_code == 200 and second.status_code == 200, (first.text, second.text)
    assert first.headers["x-total-count"] == second.headers["x-total-count"] == "3"
    assert first.json()[0]["id"] != second.json()[0]["id"]
    assert {first.json()[0]["id"], second.json()[0]["id"]} <= ids



def test_the_admin_order_type_filter_narrows_the_total(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A guard, not a reproduction: the filter already worked when this was written (ADR-111).

    What the new filter UI depends on is that the header counts the *filtered* set. A page reading
    "1–1 of 2" next to one row is the failure a pager makes visible, and `order_type` is the filter
    that had no spec for it — the two ADR-111 specs assert row sets, not totals.
    """
    user = register(client, prefix="e2e_typetotal")
    coin_order = _new_order(client, user["token"])
    plan_order = _new_order(client, user["token"])
    # The checkout only writes `coin_purchase` rows; a subscription order comes from the payment
    # path, so the column is set here to prove the count reads it (the ADR-111 pattern).
    _set_order_state(plan_order, order_type="subscription")

    def page(**params: Any) -> httpx.Response:
        response = request(
            client,
            "GET",
            "/api/v1/admin/orders",
            params={**params, "user_id": user["id"]},
            token=admin["token"],
        )
        assert response.status_code == 200, response.text
        return response

    everything = page()
    assert int(everything.headers["x-total-count"]) == 2
    assert {item["id"] for item in everything.json()} == {coin_order, plan_order}

    coin = page(order_type="coin_purchase")
    assert int(coin.headers["x-total-count"]) == 1
    assert [item["id"] for item in coin.json()] == [coin_order]

    plans = page(order_type="subscription")
    assert int(plans.headers["x-total-count"]) == 1
    assert [item["id"] for item in plans.json()] == [plan_order]

