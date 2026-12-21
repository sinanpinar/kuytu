"""A payout decision is one atomic step, and it can only be made once (ADR-120).

`service::earnings::update_payout` read the request **without a lock**, checked `status`, and then
ran two independent transactions: `consume_available_earnings` (the debit) and `update_payout` (the
decision). Two operators — or one double click on a slow page — both passed the check, both debited,
and the author lost the forwarded amount twice. The order side avoids the same race with a ledger
idempotency key (`fulfil` replays instead of crediting again); a payout has no such key, so the lock
and the compare-and-set are what this pins.

The fixture writes the `available` earning and the `pending` request directly: reaching them through
an unlock, an earnings release and a request would couple this spec to three other flows, while the
columns are the contract those flows leave for the debit to read.
"""

from __future__ import annotations

import threading
from concurrent.futures import ThreadPoolExecutor
from typing import Any

import httpx
from dbtools import create_session
from sqlalchemy import text
from support import API_BASE_URL, register, request

AMOUNT = 100
CONCURRENCY = 8


def _seed(client: httpx.Client) -> tuple[int, int]:
    """One author with **two** available earnings and one pending request for `AMOUNT`.

    Two rows on purpose. A single earning caps the damage: `consume_available_earnings` takes
    `min(amount, total - paid)`, so a second decision against the same row debits zero and the race
    hides. With two rows the second decision walks to the next one and the author loses the amount a
    second time — which is the loss this spec is about.
    """
    author = register(client, prefix="e2e_payoutrace")
    with create_session() as session:
        for index in range(2):
            session.execute(
                text(
                    "INSERT INTO author_earnings (user_id, amount, source, source_id, status) "
                    "VALUES (:user_id, :amount, 'tip', :source_id, 'available')"
                ),
                {
                    "user_id": author["id"],
                    "amount": AMOUNT,
                    "source_id": author["id"] * 1000 + index,
                },
            )
        result = session.execute(
            text(
                "INSERT INTO payout_requests (user_id, amount, status, payment_method) "
                "VALUES (:user_id, :amount, 'pending', 'bank_transfer')"
            ),
            {"user_id": author["id"], "amount": AMOUNT},
        )
        payout_id = int(result.lastrowid)
        session.commit()
    return int(author["id"]), payout_id


def _cleanup(user_id: int, payout_id: int) -> None:
    with create_session() as session:
        session.execute(text("DELETE FROM payout_requests WHERE id = :id"), {"id": payout_id})
        session.execute(
            text("DELETE FROM author_earnings WHERE user_id = :user_id"),
            {"user_id": user_id},
        )
        session.commit()


def _paid_out(user_id: int) -> int:
    with create_session() as session:
        return int(
            session.execute(
                text(
                    "SELECT COALESCE(SUM(paid_out_coins), 0) FROM author_earnings "
                    "WHERE user_id = :user_id"
                ),
                {"user_id": user_id},
            ).scalar_one()
        )


def _decide(admin_token: str, payout_id: int, barrier: threading.Barrier) -> int:
    """One `paid` decision, released together with every other worker."""
    with httpx.Client(base_url=API_BASE_URL, timeout=30.0) as client:
        barrier.wait()
        response = request(
            client,
            "PATCH",
            f"/api/v1/admin/payout-requests/{payout_id}",
            token=admin_token,
            json={"status": "paid"},
        )
        return response.status_code


def test_two_admins_cannot_pay_the_same_request_twice(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """Exactly one decision wins, and the author is debited exactly once."""
    user_id, payout_id = _seed(client)
    barrier = threading.Barrier(CONCURRENCY)
    try:
        with ThreadPoolExecutor(max_workers=CONCURRENCY) as pool:
            codes = list(
                pool.map(lambda _: _decide(admin["token"], payout_id, barrier), range(CONCURRENCY))
            )

        winners = [code for code in codes if code == 200]
        debited = _paid_out(user_id)
        assert len(winners) == 1, (
            f"expected exactly one winner, got {sorted(codes)}; "
            f"the author was debited {debited} for a payout of {AMOUNT}"
        )
        assert debited == AMOUNT, f"the author was debited {debited} for a payout of {AMOUNT}"
    finally:
        _cleanup(user_id, payout_id)


def test_a_decided_request_cannot_be_decided_again(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The sequential guard already exists — the race above is the gap, this pins the guard.

    A spec that passes on the pre-fix binary is a regression guard, not a reproduction; it is here
    so a future refactor cannot drop the guard while making the lock "simpler".
    """
    user_id, payout_id = _seed(client)
    try:
        first = request(
            client,
            "PATCH",
            f"/api/v1/admin/payout-requests/{payout_id}",
            token=admin["token"],
            json={"status": "paid"},
        )
        assert first.status_code == 200, first.text

        second = request(
            client,
            "PATCH",
            f"/api/v1/admin/payout-requests/{payout_id}",
            token=admin["token"],
            json={"status": "paid"},
        )
        assert second.status_code == 409, second.text
        assert _paid_out(user_id) == AMOUNT
    finally:
        _cleanup(user_id, payout_id)
