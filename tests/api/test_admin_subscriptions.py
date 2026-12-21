"""The admin subscription list: its filters, its total, and its pages (ADR-115).

`/admin/subscriptions` answers a plain array (the frozen contract), so the number of matches travels
in `X-Total-Count` — the shape `/admin/orders`, the report lists and every other paged admin table
uses. The old handler accepted `skip`/`limit` and reported nothing, so a page could only guess.

Each spec builds its own plan and account, and asserts against rows it created: the suite shares one
database with earlier runs, so an unqualified count belongs to nobody. The same reason keeps a spec
from assuming its rows occupy a page: `skip` is an offset into the whole filtered set, so a row is
located by walking the pages, never by expecting to be first (ADR-130).
"""

from __future__ import annotations

import uuid
from typing import Any

import httpx
from support import register, request, unique


def _plan(client: httpx.Client, admin: dict[str, Any], price: int = 40) -> int:
    """One active plan, so a subscription has something to attach to."""
    created = request(
        client,
        "POST",
        "/api/v1/admin/subscription-plans",
        token=admin["token"],
        json={"name": unique("e2e_adm_sub_plan"), "price": price, "duration_days": 30},
    )
    assert created.status_code == 201, created.text
    return int(created.json()["id"])


def _subscribe(client: httpx.Client, token: str, plan_id: int) -> int:
    """Buy one period with coins: the only way a subscription row comes into being."""
    funded = request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=token,
        json={"coins": 500, "idempotency_key": uuid.uuid4().hex},
    )
    assert funded.status_code == 201, funded.text
    bought = request(
        client,
        "POST",
        "/api/v1/subscriptions",
        token=token,
        json={"plan_id": plan_id, "idempotency_key": uuid.uuid4().hex},
    )
    assert bought.status_code == 201, bought.text
    return int(bought.json()["subscription"]["id"])


def _page(
    client: httpx.Client, admin: dict[str, Any], **params: Any
) -> httpx.Response:
    return request(
        client, "GET", "/api/v1/admin/subscriptions", params=params, token=admin["token"]
    )


def test_the_admin_subscription_page_reports_its_total(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The header counts the filtered set; a one-row page still reports the whole set."""
    plan = _plan(client, admin)
    user = register(client, prefix="e2e_admsub")
    _subscribe(client, user["token"], plan)

    page = _page(client, admin, status="active")
    assert page.status_code == 200, page.text
    assert page.headers["x-total-count"].isdigit(), page.headers
    total = int(page.headers["x-total-count"])
    assert total >= 1
    assert total >= len(page.json())

    narrow = _page(client, admin, status="active", limit=1)
    assert narrow.status_code == 200, narrow.text
    assert len(narrow.json()) == 1
    assert int(narrow.headers["x-total-count"]) == total


def test_the_admin_subscription_total_is_the_same_on_every_page(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """`skip` moves the rows, never the total — and two pages may not repeat a row."""
    plan = _plan(client, admin)
    first_user = register(client, prefix="e2e_admsub_a")
    second_user = register(client, prefix="e2e_admsub_b")
    mine = {
        _subscribe(client, first_user["token"], plan),
        _subscribe(client, second_user["token"], plan),
    }

    first = _page(client, admin, status="active", limit=1, skip=0)
    second = _page(client, admin, status="active", limit=1, skip=1)
    assert first.status_code == 200 and second.status_code == 200, (first.text, second.text)
    assert first.headers["x-total-count"] == second.headers["x-total-count"]
    assert first.json()[0]["id"] != second.json()[0]["id"]

    # The page *offsets* are global, so the two rows above are whatever the database orders first —
    # every earlier run leaves active subscriptions behind. Walking the pages is what proves the two
    # rows this spec created are in the filtered set at all (ADR-130).
    total = int(first.headers["x-total-count"])
    seen: set[int] = set()
    for skip in range(0, total, 100):
        page = _page(client, admin, status="active", limit=100, skip=skip)
        assert page.status_code == 200, page.text
        seen.update(row["id"] for row in page.json())
    assert mine <= seen, (mine, total)


def test_the_admin_subscription_total_follows_the_filter(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A status filter narrows the count, so a tab's "of N" matches the rows it shows."""
    plan = _plan(client, admin)
    user = register(client, prefix="e2e_admsub_f")
    _subscribe(client, user["token"], plan)

    active = _page(client, admin, status="active")
    cancelled = _page(client, admin, status="cancelled")
    assert active.status_code == 200 and cancelled.status_code == 200, (
        active.text,
        cancelled.text,
    )
    assert int(active.headers["x-total-count"]) >= 1
    assert cancelled.json() == []
    assert int(cancelled.headers["x-total-count"]) == 0
