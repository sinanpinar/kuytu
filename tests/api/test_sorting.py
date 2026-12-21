"""Server-side sorting on the admin list endpoints (F-23).

The endpoints used to sort a fixed column and let the browser re-sort only the fetched page.
They now accept `?sort=&order=` validated against a per-endpoint whitelist; an unknown column or
an invalid direction is rejected before any SQL runs.
"""

from __future__ import annotations

from typing import Any

import httpx
import pytest
from support import request, status_of

ENDPOINTS = [
    "/api/v1/admin/orders",
    "/api/v1/admin/payout-requests",
    "/api/v1/admin/audit-log",
]


@pytest.mark.parametrize("path", ENDPOINTS)
@pytest.mark.parametrize(
    "params",
    [{"sort": "id", "order": "asc"}, {"sort": "id", "order": "desc"}],
)
def test_whitelisted_sort_is_accepted(
    client: httpx.Client, admin: dict[str, Any], path: str, params: dict[str, str]
) -> None:
    assert status_of(client, "GET", path, token=admin["token"], params=params) == 200


@pytest.mark.parametrize("path", ENDPOINTS)
def test_unknown_sort_column_is_rejected(
    client: httpx.Client, admin: dict[str, Any], path: str
) -> None:
    response = request(
        client, "GET", path, token=admin["token"], params={"sort": "drop table"}
    )
    assert response.status_code == 422, response.text


@pytest.mark.parametrize("path", ENDPOINTS)
def test_invalid_sort_direction_is_rejected(
    client: httpx.Client, admin: dict[str, Any], path: str
) -> None:
    response = request(client, "GET", path, token=admin["token"], params={"order": "sideways"})
    assert response.status_code == 422, response.text
