"""Admin user directory (`GET /admin/users`, ADR-035).

The directory is what makes `/admin/users/{id}` reachable: an admin searches by name/address,
optionally filters by role or sanction state, and the ordering happens in SQL.
"""

from __future__ import annotations

from typing import Any

import httpx
import pytest
from support import make_moderator, register, request, status_of

ENDPOINT = "/api/v1/admin/users"


def test_admins_can_list_users(client: httpx.Client, admin: dict[str, Any]) -> None:
    # Scoped by the admin's own address: the directory is paginated, so the first page is not
    # guaranteed to contain a given row once the shared test database has enough accounts.
    response = request(
        client, "GET", ENDPOINT, token=admin["token"], params={"q": admin["email"]}
    )
    assert response.status_code == 200, response.text
    rows = response.json()
    assert isinstance(rows, list)
    assert any(row["email"] == admin["email"] for row in rows)
    # The directory carries the moderation state, not just the public profile.
    assert {"email", "is_active", "banned_at"} <= set(rows[0])
    assert response.headers["x-total-count"].isdigit()


def test_search_matches_username_and_address(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    target = register(client, prefix="e2e_adminsearch")
    found = request(
        client, "GET", ENDPOINT, token=admin["token"], params={"q": target["username"]}
    )
    assert found.status_code == 200
    assert target["username"] in [row["username"] for row in found.json()]

    by_email = request(
        client, "GET", ENDPOINT, token=admin["token"], params={"q": target["email"]}
    )
    assert target["username"] in [row["username"] for row in by_email.json()]


def test_role_filter_narrows_the_result(client: httpx.Client, admin: dict[str, Any]) -> None:
    moderator = make_moderator(client, admin["token"], register(client, prefix="e2e_adminmod"))
    response = request(client, "GET", ENDPOINT, token=admin["token"], params={"role": "moderator"})
    assert response.status_code == 200
    rows = response.json()
    assert all(row["role"] == "moderator" for row in rows)
    assert moderator["username"] in [row["username"] for row in rows]


def test_ordering_is_whitelisted(client: httpx.Client, admin: dict[str, Any]) -> None:
    accepted = request(
        client,
        "GET",
        ENDPOINT,
        token=admin["token"],
        params={"sort": "username", "order": "asc"},
    )
    assert accepted.status_code == 200
    assert status_of(client, "GET", ENDPOINT, token=admin["token"], params={"sort": "evil"}) == 422
    assert (
        status_of(client, "GET", ENDPOINT, token=admin["token"], params={"order": "sideways"})
        == 422
    )


def test_directory_requires_admin(
    client: httpx.Client, reader: dict[str, Any], moderator: dict[str, Any]
) -> None:
    assert status_of(client, "GET", ENDPOINT) == 401
    assert status_of(client, "GET", ENDPOINT, token=reader["token"]) == 403
    assert status_of(client, "GET", ENDPOINT, token=moderator["token"]) == 403


def test_single_user_lookup_matches_the_directory(
    client: httpx.Client, admin: dict[str, Any], reader: dict[str, Any]
) -> None:
    response = request(client, "GET", f"{ENDPOINT}/{reader['id']}", token=admin["token"])
    assert response.status_code == 200, response.text
    assert response.json()["username"] == reader["username"]

    missing = request(client, "GET", f"{ENDPOINT}/99999999", token=admin["token"])
    assert missing.status_code == 404


@pytest.mark.parametrize("status", ["active", "banned", "suspended", "shadow_banned"])
def test_status_filter_is_accepted(
    client: httpx.Client, admin: dict[str, Any], status: str
) -> None:
    assert (
        status_of(client, "GET", ENDPOINT, token=admin["token"], params={"status": status}) == 200
    )
