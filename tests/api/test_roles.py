"""Roles and permissions: the access matrix, role changes and privilege escalation."""

from __future__ import annotations

from typing import Any

import httpx
import jwt
import pytest
from support import (
    assert_error,
    create_story,
    login_tokens,
    make_moderator,
    register,
    request,
    set_role,
    status_of,
)

MODERATOR_ONLY = [
    ("GET", "/api/v1/moderation/queue"),
    ("GET", "/api/v1/admin/banned-terms"),
    ("GET", "/api/v1/reports/content"),
    ("GET", "/api/v1/reports/copyright"),
    ("GET", "/api/v1/reports/error"),
]
ADMIN_ONLY = [
    ("GET", "/api/v1/admin/audit-log"),
    ("GET", "/api/v1/admin/orders"),
    ("GET", "/api/v1/admin/subscriptions"),
    ("GET", "/api/v1/admin/payout-requests"),
    ("GET", "/api/v1/admin/ad-placements"),
    ("GET", "/api/v1/admin/subscription-plans"),
]


@pytest.mark.parametrize(("method", "path"), MODERATOR_ONLY)
def test_moderator_endpoints_reject_anonymous_and_regular_users(
    client: httpx.Client, reader: dict[str, Any], method: str, path: str
) -> None:
    assert_error(request(client, method, path), 401, "UNAUTHORIZED")
    assert_error(request(client, method, path, token=reader["token"]), 403, "FORBIDDEN")


@pytest.mark.parametrize(("method", "path"), MODERATOR_ONLY)
def test_moderator_endpoints_accept_moderators_and_admins(
    client: httpx.Client,
    moderator: dict[str, Any],
    admin: dict[str, Any],
    method: str,
    path: str,
) -> None:
    assert status_of(client, method, path, token=moderator["token"]) == 200
    assert status_of(client, method, path, token=admin["token"]) == 200


@pytest.mark.parametrize(("method", "path"), ADMIN_ONLY)
def test_admin_endpoints_reject_everyone_but_admins(  # noqa: PLR0913 — one fixture per role
    client: httpx.Client,
    reader: dict[str, Any],
    moderator: dict[str, Any],
    admin: dict[str, Any],
    method: str,
    path: str,
) -> None:
    assert status_of(client, method, path) == 401
    assert status_of(client, method, path, token=reader["token"]) == 403
    assert status_of(client, method, path, token=moderator["token"]) == 403
    assert status_of(client, method, path, token=admin["token"]) == 200


def test_any_signed_in_user_may_write_content(
    client: httpx.Client, reader: dict[str, Any]
) -> None:
    """Authoring is not a role: ownership is what protects a story."""
    story = create_story(client, reader["token"])
    assert story["author_id"] == reader["id"]


def test_story_writes_require_a_session(client: httpx.Client) -> None:
    assert_error(
        request(client, "POST", "/api/v1/stories", json={"title": "Anonymous"}),
        401,
        "UNAUTHORIZED",
    )


def test_category_writes_are_admin_only(
    client: httpx.Client, moderator: dict[str, Any], admin: dict[str, Any]
) -> None:
    from support import unique

    slug = unique("e2e-cat").replace("_", "-")
    payload = {"name": "E2E Category", "slug": slug}

    assert_error(
        request(client, "POST", "/api/v1/categories", json=payload), 401, "UNAUTHORIZED"
    )
    assert_error(
        request(client, "POST", "/api/v1/categories", json=payload, token=moderator["token"]),
        403,
        "FORBIDDEN",
    )
    created = request(client, "POST", "/api/v1/categories", json=payload, token=admin["token"])
    assert created.status_code == 201, created.text

    patched = request(
        client,
        "PATCH",
        f"/api/v1/categories/{created.json()['id']}",
        json={"is_active": False},
        token=admin["token"],
    )
    assert patched.status_code == 200, patched.text
    assert patched.json()["is_active"] is False


def test_admin_can_change_a_users_role(client: httpx.Client, admin: dict[str, Any]) -> None:
    user = register(client)
    response = set_role(client, admin["token"], user["id"], "author")
    assert response.status_code == 200, response.text
    assert response.json()["role"] == "author"

    # A new sign-in carries the role too.
    fresh = login_tokens(client, user["email"], user["password"])
    assert fresh["user"]["role"] == "author"


def test_refresh_carries_the_current_role(client: httpx.Client, admin: dict[str, Any]) -> None:
    """A role change must not wait for the refresh token or a second sign-in."""
    user = register(client)
    assert set_role(client, admin["token"], user["id"], "moderator").status_code == 200

    # The access token from registration still claims "user"; rotating it has to read the
    # database instead of reusing the role cached with the refresh token.
    rotated = request(
        client,
        "POST",
        "/api/v1/auth/refresh",
        json={"refresh_token": user["refresh_token"]},
    )
    assert rotated.status_code == 200, rotated.text
    token = rotated.json()["access_token"]
    assert jwt.decode(token, options={"verify_signature": False})["role"] == "moderator"
    assert status_of(client, "GET", "/api/v1/moderation/queue", token=token) == 200


def test_role_change_is_idempotent(client: httpx.Client, admin: dict[str, Any]) -> None:
    user = register(client)
    assert set_role(client, admin["token"], user["id"], "moderator").status_code == 200
    again = set_role(client, admin["token"], user["id"], "moderator")
    assert again.status_code == 200
    assert again.json()["role"] == "moderator"


def test_regular_users_cannot_change_roles(client: httpx.Client, reader: dict[str, Any]) -> None:
    target = register(client)
    assert_error(set_role(client, reader["token"], target["id"], "admin"), 403, "FORBIDDEN")


def test_moderators_cannot_change_roles(client: httpx.Client, moderator: dict[str, Any]) -> None:
    target = register(client)
    assert_error(set_role(client, moderator["token"], target["id"], "admin"), 403, "FORBIDDEN")


def test_an_admin_cannot_change_their_own_role(client: httpx.Client, admin: dict[str, Any]) -> None:
    assert_error(set_role(client, admin["token"], admin["id"], "user"), 403, "FORBIDDEN")


def test_an_admin_cannot_change_another_admin(client: httpx.Client, admin: dict[str, Any]) -> None:
    other = make_moderator(client, admin["token"], register(client, prefix="e2e_mod2"))
    assert set_role(client, admin["token"], other["id"], "admin").status_code == 200

    assert_error(set_role(client, admin["token"], other["id"], "user"), 403, "FORBIDDEN")


def test_role_change_rejects_an_unknown_role(client: httpx.Client, admin: dict[str, Any]) -> None:
    user = register(client)
    response = request(
        client,
        "PATCH",
        f"/api/v1/admin/users/{user['id']}/role",
        json={"role": "superuser"},
        token=admin["token"],
    )
    assert_error(response, 422, "VALIDATION_ERROR")


def test_role_change_on_a_missing_user_is_404(client: httpx.Client, admin: dict[str, Any]) -> None:
    assert_error(set_role(client, admin["token"], 999_999_999, "author"), 404, "NOT_FOUND")


def test_demotion_revokes_privileges_immediately(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A demoted moderator's existing access token must stop working on privileged routes."""
    promoted = make_moderator(client, admin["token"], register(client, prefix="e2e_demote"))
    assert status_of(client, "GET", "/api/v1/moderation/queue", token=promoted["token"]) == 200

    assert set_role(client, admin["token"], promoted["id"], "user").status_code == 200

    # Same token, no re-login: the role is verified against the database.
    assert_error(
        request(client, "GET", "/api/v1/moderation/queue", token=promoted["token"]),
        403,
        "FORBIDDEN",
    )
