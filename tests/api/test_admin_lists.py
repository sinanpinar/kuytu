"""The five staff lists that still guessed their size: their totals and their pages (ADR-116).

`/admin/payout-requests`, `/admin/audit-log`, `/admin/subscription-plans`, `/admin/ad-campaigns` and
`/admin/banned-terms` all took `skip`/`limit` and reported nothing, so a page could not tell "the last
page" from "the first of several" — and `/admin/subscription-plans` ignored both parameters outright
while its contract declared them. Each list now answers `X-Total-Count` over the identical `WHERE`
(ADR-115's shape) and every page keeps its filters.

The suite shares one database with earlier runs, so these specs assert either an exact count over a
filter they control, or the invariants a pager really needs: `limit=1` returns one row, `skip` moves
the rows, and the total does not move with them.
"""

from __future__ import annotations

import uuid
from typing import Any

import httpx
from dbtools import create_session
from sqlalchemy import text
from support import register, request, unique


def _total(response: httpx.Response) -> int:
    """The header, read the way the frontend reads it — a missing one is a failure, not a zero."""
    header = response.headers["x-total-count"]
    assert header.isdigit(), response.headers
    return int(header)


def _two_pages(
    client: httpx.Client, admin: dict[str, Any], path: str, **params: Any
) -> tuple[httpx.Response, httpx.Response]:
    """Page 1 and page 2 of one row each, over the same filters."""
    first = request(client, "GET", path, params={**params, "limit": 1, "skip": 0}, token=admin["token"])
    second = request(client, "GET", path, params={**params, "limit": 1, "skip": 1}, token=admin["token"])
    assert first.status_code == 200 and second.status_code == 200, (first.text, second.text)
    return first, second


# ── Payout requests ────────────────────────────────────────────────────────


def _delete_rows(table: str, ids: list[int]) -> None:
    """Remove this spec's fixture rows; the suite shares one database with every earlier run."""
    with create_session() as session:
        for row_id in ids:
            session.execute(text(f"DELETE FROM {table} WHERE id = :id"), {"id": row_id})
        session.commit()


def test_the_payout_list_reports_its_total(client: httpx.Client, admin: dict[str, Any]) -> None:
    """Two fixture requests are enough: the header counts them and `skip` walks them.

    The rows are inserted rather than requested because reaching `POST /authors/me/payout-request`
    needs released earnings, and that path is already covered by `test_earnings_and_payouts`; what
    this spec pins is the list contract.
    """
    user = register(client, prefix="e2e_payouttotal")
    ids: list[int] = []
    try:
        with create_session() as session:
            for amount in (100, 200):
                result = session.execute(
                    text(
                        "INSERT INTO payout_requests (user_id, amount, status, payment_method) "
                        "VALUES (:user_id, :amount, 'pending', 'bank_transfer')"
                    ),
                    {"user_id": user["id"], "amount": amount},
                )
                ids.append(int(result.lastrowid))
            session.commit()

        first, second = _two_pages(client, admin, "/api/v1/admin/payout-requests")
        assert len(first.json()) == 1, first.text
        assert len(second.json()) == 1, second.text
        assert first.json()[0]["id"] != second.json()[0]["id"]
        assert _total(first) == _total(second)
        assert _total(first) >= 2
        assert {first.json()[0]["id"], second.json()[0]["id"]} <= set(ids)
    finally:
        _delete_rows("payout_requests", ids)


# ── Audit log ──────────────────────────────────────────────────────────────


def test_the_audit_log_reports_the_total_it_filters(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The header counts the *filtered* set: it is the number the log's pager needs.

    `action` is scoped to a value this spec invents, because the log is database-wide and every
    other run writes entries of its own.
    """
    action = unique("e2e_audit")[:50]
    ids: list[int] = []
    try:
        with create_session() as session:
            for target_id in (1, 2, 3):
                result = session.execute(
                    text(
                        "INSERT INTO audit_log (actor_id, action, target_type, target_id, details) "
                        "VALUES (NULL, :action, 'e2e_list', :target_id, NULL)"
                    ),
                    {"action": action, "target_id": target_id},
                )
                ids.append(int(result.lastrowid))
            session.commit()

        page = request(
            client,
            "GET",
            "/api/v1/admin/audit-log",
            params={"action": action},
            token=admin["token"],
        )
        assert page.status_code == 200, page.text
        assert _total(page) == 3
        assert {item["id"] for item in page.json()} == set(ids)

        first, second = _two_pages(client, admin, "/api/v1/admin/audit-log", action=action)
        assert len(first.json()) == 1 and len(second.json()) == 1
        assert first.json()[0]["id"] != second.json()[0]["id"]
        assert _total(first) == _total(second) == 3
    finally:
        _delete_rows("audit_log", ids)


# ── Subscription plans ─────────────────────────────────────────────────────


def test_the_plan_list_pages(client: httpx.Client, admin: dict[str, Any]) -> None:
    """`skip`/`limit` were declared in the contract and ignored by the handler (ADR-116).

    The seeded plans make the directory non-empty on every stack, so the assertions need no fixture.
    """
    page = request(client, "GET", "/api/v1/admin/subscription-plans", token=admin["token"])
    assert page.status_code == 200, page.text
    total = _total(page)
    assert total >= 1
    # `len(page.json()) == total` held only while the table was smaller than one page: the suite
    # shares one database with earlier runs and every run adds plans, so the default page was
    # capped at 50 while `total` said 67 (ADR-130). Walking the pages proves more than the old
    # assertion did — the pages must partition the filtered set exactly, no gap and no repeat.
    seen: list[int] = []
    for skip in range(0, total, 100):
        chunk = request(
            client,
            "GET",
            "/api/v1/admin/subscription-plans",
            params={"limit": 100, "skip": skip},
            token=admin["token"],
        )
        assert chunk.status_code == 200, chunk.text
        assert _total(chunk) == total
        seen.extend(row["id"] for row in chunk.json())
    assert len(seen) == len(set(seen)) == total

    first, second = _two_pages(client, admin, "/api/v1/admin/subscription-plans")
    assert len(first.json()) == 1, first.text
    assert len(second.json()) == 1, second.text
    assert first.json()[0]["id"] != second.json()[0]["id"]
    assert _total(first) == _total(second) == total


# ── Ad campaigns ───────────────────────────────────────────────────────────


def test_the_campaign_list_counts_what_it_filters(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """`placement_id` narrows both the rows and the total, so a filtered tab's "of N" is honest.

    Two campaigns are created on the placement: a clean stack holds exactly the rows this spec
    writes, and one row would leave no second page to walk.
    """
    placements = request(client, "GET", "/api/v1/admin/ad-placements", token=admin["token"])
    assert placements.status_code == 200, placements.text
    header = next((item for item in placements.json() if item["location"] == "header"), None)
    assert header is not None, "the default placements must exist after the migration"

    campaign_ids: list[int] = []
    for _ in range(2):
        created = request(
            client,
            "POST",
            "/api/v1/admin/ad-campaigns",
            token=admin["token"],
            json={
                "title": unique("e2e_total_campaign"),
                "placement_id": header["id"],
                "target_url": "https://kuytu.dev/promo",
                "text_html": "<p>Sponsored reading</p>",
                "impression_limit": 0,
                "click_limit": 0,
                "is_active": True,
            },
        )
        assert created.status_code == 201, created.text
        campaign_ids.append(created.json()["id"])

    page = request(
        client,
        "GET",
        "/api/v1/admin/ad-campaigns",
        params={"placement_id": header["id"]},
        token=admin["token"],
    )
    assert page.status_code == 200, page.text
    total = _total(page)
    assert total >= 2
    assert set(campaign_ids) <= {item["id"] for item in page.json()}

    first, second = _two_pages(
        client, admin, "/api/v1/admin/ad-campaigns", placement_id=header["id"]
    )
    assert len(first.json()) == 1 and len(second.json()) == 1
    assert first.json()[0]["id"] != second.json()[0]["id"]
    assert _total(first) == _total(second) == total



# ── Banned terms ───────────────────────────────────────────────────────────


def test_the_banned_term_list_pages(client: httpx.Client, admin: dict[str, Any]) -> None:
    """The term list is database-wide, so the assertions are the pager's, not an exact count.

    Two terms are created rather than relying on whatever an earlier run left behind: a stack whose
    term table holds one row would otherwise answer an empty second page and fail for the fixture
    rather than for the endpoint.
    """
    term_ids: list[int] = []
    for suffix in ("a", "b"):
        created = request(
            client,
            "POST",
            "/api/v1/admin/banned-terms",
            token=admin["token"],
            json={"term": unique(f"e2ebannedtotal{suffix}"), "is_regex": False},
        )
        assert created.status_code == 201, created.text
        term_ids.append(created.json()["id"])
    try:
        first, second = _two_pages(client, admin, "/api/v1/admin/banned-terms")
        assert len(first.json()) == 1, first.text
        assert len(second.json()) == 1, second.text
        assert first.json()[0]["id"] != second.json()[0]["id"]
        assert _total(first) == _total(second)
        assert _total(first) >= 2
    finally:
        for term_id in term_ids:
            request(
                client,
                "DELETE",
                f"/api/v1/admin/banned-terms/{term_id}",
                token=admin["token"],
            )


# ── Audit-log filters (ADR-117) ────────────────────────────────────────────
#
# These are **guards, not reproductions**: `action` and `target_type` already narrowed the list and
# its `X-Total-Count` when this file was written (ADR-116). What the new filter UI relies on is that
# they keep doing it, that they AND together, and that an unknown value answers an empty page
# rather than the unfiltered one — the failure ADR-111 found on `/admin/orders`.


def _audit_row(action: str, target_type: str, target_id: int) -> int:
    """One audit row with the caller's action and target, so a spec scopes its own data."""
    with create_session() as session:
        result = session.execute(
            text(
                "INSERT INTO audit_log (actor_id, action, target_type, target_id, details) "
                "VALUES (NULL, :action, :target_type, :target_id, NULL)"
            ),
            {"action": action, "target_type": target_type, "target_id": target_id},
        )
        session.commit()
        return int(result.lastrowid)


def _audit_page(client: httpx.Client, admin: dict[str, Any], **params: Any) -> httpx.Response:
    response = request(
        client, "GET", "/api/v1/admin/audit-log", params=params, token=admin["token"]
    )
    assert response.status_code == 200, response.text
    return response


def test_the_audit_target_filter_narrows_the_rows_and_the_total(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The header counts what the filter matches, so a pill's "of N" cannot exceed the rows."""
    action = unique("e2e_auditscope")[:50]
    ids = [
        _audit_row(action, "e2e_scope_alpha", 1),
        _audit_row(action, "e2e_scope_alpha", 2),
        _audit_row(action, "e2e_scope_beta", 3),
    ]
    try:
        everything = _audit_page(client, admin, action=action)
        assert _total(everything) == 3
        assert {item["id"] for item in everything.json()} == set(ids)

        narrowed = _audit_page(client, admin, action=action, target_type="e2e_scope_alpha")
        assert _total(narrowed) == 2
        assert {item["id"] for item in narrowed.json()} == set(ids[:2])
        assert {item["target_type"] for item in narrowed.json()} == {"e2e_scope_alpha"}
    finally:
        _delete_rows("audit_log", ids)


def test_the_audit_filters_and_together(client: httpx.Client, admin: dict[str, Any]) -> None:
    """Two filters are one predicate: each candidate row has to satisfy both."""
    first = unique("e2e_audit_a")[:50]
    second = unique("e2e_audit_b")[:50]
    ids = [
        _audit_row(first, "e2e_and_x", 1),
        _audit_row(first, "e2e_and_y", 2),
        _audit_row(second, "e2e_and_x", 3),
    ]
    try:
        both = _audit_page(client, admin, action=first, target_type="e2e_and_x")
        assert _total(both) == 1
        assert [item["id"] for item in both.json()] == [ids[0]]

        # The other half of each pair is still reachable on its own — a filter that matched nothing
        # would satisfy the assertion above for the wrong reason.
        assert _total(_audit_page(client, admin, action=first)) == 2
        assert _total(_audit_page(client, admin, target_type="e2e_and_x")) == 2
    finally:
        _delete_rows("audit_log", ids)


def test_an_unknown_audit_filter_answers_an_empty_page(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The vocabulary is a UI convenience, not a validated enum: a typo matches nothing.

    Pinned on purpose. A `422` instead would reject any action a writer adds before the frontend's
    generated module catches up — and that window is meant to be a CI failure, not a request the
    operator has to explain away.
    """
    known = unique("e2e_audit_known")[:50]
    ids = [_audit_row(known, "e2e_known_target", 1)]
    try:
        assert _total(_audit_page(client, admin, action=known)) == 1

        absent = unique("e2e_audit_absent")[:50]
        empty = _audit_page(client, admin, action=absent)
        assert empty.json() == []
        assert _total(empty) == 0

        mixed = _audit_page(client, admin, action=absent, target_type="e2e_known_target")
        assert mixed.json() == []
        assert _total(mixed) == 0
    finally:
        _delete_rows("audit_log", ids)



# ── AI job console: a table that grows and reports nothing (ADR-120) ───────
#
# `/admin/ai-stories/jobs` answered **every** job of every account in one body — no `skip`, no
# `limit`, no count. A moderation surface over a growing table cannot say "of N", and an operator
# cannot reach the second page at all; this is the shape ADR-116 closed on five other lists.


def test_the_ai_job_list_reports_a_total(client: httpx.Client, admin: dict[str, Any]) -> None:
    """The header exists, and a one-row page still reports the whole set."""
    page = request(client, "GET", "/api/v1/admin/ai-stories/jobs", token=admin["token"])
    assert page.status_code == 200, page.text
    total = _total(page)
    assert total >= 0

    narrow = request(
        client,
        "GET",
        "/api/v1/admin/ai-stories/jobs",
        params={"limit": 1},
        token=admin["token"],
    )
    assert narrow.status_code == 200, narrow.text
    assert int(narrow.headers["x-total-count"]) == total
    if total > 0:
        assert len(narrow.json()) == 1

