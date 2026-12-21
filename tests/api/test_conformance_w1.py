"""Contract tests for the wave-W1 endpoints, run against *either* implementation.

This module is the migration gate (ADR-060). It touches no application package and creates no
account: it logs in with the bootstrap admin, so the same file passes against the Python API and
against the Rust API, and a difference between them fails here instead of breaking the frontend
after cutover.

    API_BASE_URL=http://api:8000 pytest /tests/test_conformance_w1.py -q
    API_BASE_URL=http://api-rs:8001 API_CONFORMANCE=1 pytest /tests/test_conformance_w1.py -q

Everything asserted below was observed in the Python responses first: field order, the Pydantic
datetime format (no fractional part for a second-precision value) and each error's wording.
"""

from __future__ import annotations

import os

import httpx
from support import ADMIN_EMAIL, ADMIN_PASSWORD, assert_error, login_tokens, request

LOGIN = "/api/v1/auth/login"
REFRESH = "/api/v1/auth/refresh"
LOGOUT = "/api/v1/auth/logout"
LOGOUT_ALL = "/api/v1/auth/logout-all"
ME = "/api/v1/users/me"

#: The key order of the two token responses. A reordered struct is an API change, so it is
#: asserted rather than assumed.
TOKEN_KEYS = [
    "access_token",
    "refresh_token",
    "token_type",
    "expires_in",
    "refresh_expires_in",
    "user",
]
REFRESH_KEYS = [
    "access_token",
    "refresh_token",
    "token_type",
    "expires_in",
    "refresh_expires_in",
]
USER_PUBLIC_KEYS = ["id", "username", "display_name", "biography", "role", "created_at"]
USER_RESPONSE_KEYS = [
    *USER_PUBLIC_KEYS,
    "email",
    "email_verified_at",
    "is_active",
    "is_shadow_banned",
]
CATEGORY_KEYS = [
    "id",
    "name",
    "slug",
    "description",
    "parent_id",
    "is_active",
    "created_at",
]
TAG_KEYS = ["id", "name", "slug", "is_active", "created_at"]


def test_login_returns_the_documented_session_shape(client: httpx.Client) -> None:
    response = request(
        client, "POST", LOGIN, json={"identifier": ADMIN_EMAIL, "password": ADMIN_PASSWORD}
    )
    assert response.status_code == 200, response.text
    body = response.json()
    assert list(body) == TOKEN_KEYS
    assert body["token_type"] == "bearer"
    assert body["expires_in"] > 0 and body["refresh_expires_in"] > 0
    assert list(body["user"]) == USER_PUBLIC_KEYS
    # A password hash must never travel.
    assert "password_hash" not in response.text


def test_login_accepts_the_legacy_email_key(client: httpx.Client) -> None:
    response = request(
        client, "POST", LOGIN, json={"email": ADMIN_EMAIL, "password": ADMIN_PASSWORD}
    )
    assert response.status_code == 200, response.text


def test_login_trims_surrounding_whitespace(client: httpx.Client) -> None:
    response = request(
        client,
        "POST",
        LOGIN,
        json={"identifier": f"  {ADMIN_EMAIL}  ", "password": ADMIN_PASSWORD},
    )
    assert response.status_code == 200, response.text


def test_a_wrong_password_and_an_unknown_account_are_indistinguishable(
    client: httpx.Client,
) -> None:
    wrong = request(
        client, "POST", LOGIN, json={"identifier": ADMIN_EMAIL, "password": "WrongPassw0rd!"}
    )
    unknown = request(
        client,
        "POST",
        LOGIN,
        json={"identifier": "nobody@kuytu.dev", "password": "WrongPassw0rd!"},
    )
    assert_error(wrong, 401, "UNAUTHORIZED")
    assert_error(unknown, 401, "UNAUTHORIZED")
    assert wrong.json()["error"]["message"] == unknown.json()["error"]["message"]


def test_me_needs_a_token_and_answers_the_full_profile(client: httpx.Client) -> None:
    assert_error(request(client, "GET", ME), 401, "UNAUTHORIZED")

    token = login_tokens(client, ADMIN_EMAIL, ADMIN_PASSWORD)["access_token"]
    me = request(client, "GET", ME, token=token)
    assert me.status_code == 200, me.text
    body = me.json()
    assert list(body) == USER_RESPONSE_KEYS
    assert body["role"] == "admin"
    assert body["email"] == ADMIN_EMAIL
    # A second-precision timestamp has no fractional part (Pydantic's isoformat).
    assert "T" in body["created_at"] and "." not in body["created_at"]


def test_me_rejects_a_malformed_token(client: httpx.Client) -> None:
    assert_error(request(client, "GET", ME, token="not-a-jwt"), 401, "UNAUTHORIZED")


def test_refresh_rotates_both_tokens(client: httpx.Client) -> None:
    session = login_tokens(client, ADMIN_EMAIL, ADMIN_PASSWORD)
    rotated = request(client, "POST", REFRESH, json={"refresh_token": session["refresh_token"]})
    assert rotated.status_code == 200, rotated.text
    body = rotated.json()
    assert list(body) == REFRESH_KEYS
    assert body["refresh_token"] != session["refresh_token"]
    assert body["expires_in"] == session["expires_in"]

    # The rotated access token must be usable.
    assert request(client, "GET", ME, token=body["access_token"]).status_code == 200


def test_a_replayed_refresh_token_returns_the_same_pair(client: httpx.Client) -> None:
    """Parallel tabs must not look like theft while inside the grace window."""
    session = login_tokens(client, ADMIN_EMAIL, ADMIN_PASSWORD)
    first = request(client, "POST", REFRESH, json={"refresh_token": session["refresh_token"]})
    replay = request(client, "POST", REFRESH, json={"refresh_token": session["refresh_token"]})
    assert first.status_code == 200, first.text
    assert replay.status_code == 200, replay.text
    assert replay.json()["refresh_token"] == first.json()["refresh_token"]
    assert replay.json()["access_token"] == first.json()["access_token"]


def test_an_unknown_refresh_token_is_rejected(client: httpx.Client) -> None:
    assert_error(
        request(client, "POST", REFRESH, json={"refresh_token": "nope"}), 401, "UNAUTHORIZED"
    )


def test_logout_revokes_the_refresh_token(client: httpx.Client) -> None:
    session = login_tokens(client, ADMIN_EMAIL, ADMIN_PASSWORD)
    out = request(client, "POST", LOGOUT, json={"refresh_token": session["refresh_token"]})
    assert out.status_code == 200, out.text
    assert out.json() == {"message": "Successfully logged out"}
    assert_error(
        request(client, "POST", REFRESH, json={"refresh_token": session["refresh_token"]}),
        401,
        "UNAUTHORIZED",
    )


def test_logout_all_revokes_every_session(client: httpx.Client) -> None:
    first = login_tokens(client, ADMIN_EMAIL, ADMIN_PASSWORD)
    second = login_tokens(client, ADMIN_EMAIL, ADMIN_PASSWORD)

    response = request(client, "POST", LOGOUT_ALL, token=first["access_token"])
    assert response.status_code == 200, response.text
    assert response.json() == {"message": "All sessions closed"}

    for token in (first["refresh_token"], second["refresh_token"]):
        assert_error(
            request(client, "POST", REFRESH, json={"refresh_token": token}), 401, "UNAUTHORIZED"
        )


def test_the_catalog_lists_answer_the_documented_shape(client: httpx.Client) -> None:
    for path, keys in (
        ("/api/v1/categories", CATEGORY_KEYS),
        ("/api/v1/tags", TAG_KEYS),
    ):
        response = request(client, "GET", path, params={"limit": 5})
        assert response.status_code == 200, response.text
        body = response.json()
        assert isinstance(body, list)
        assert len(body) <= 5
        for row in body:
            assert list(row) == keys, (path, list(row))


def test_a_missing_category_and_tag_answer_the_not_found_envelope(
    client: httpx.Client,
) -> None:
    category = request(client, "GET", "/api/v1/categories/99999999")
    assert_error(category, 404, "NOT_FOUND")
    assert category.json()["error"]["message"] == "Category not found"

    tag = request(client, "GET", "/api/v1/tags/99999999")
    assert_error(tag, 404, "NOT_FOUND")
    assert tag.json()["error"]["message"] == "Tag not found"


def test_the_pagination_bounds_are_enforced(client: httpx.Client) -> None:
    over = request(client, "GET", "/api/v1/categories", params={"limit": 101})
    assert over.status_code == 422
    assert over.json()["error"]["code"] == "VALIDATION_ERROR"
    assert over.json()["error"]["message"] == "limit must be at most 100"

    zero = request(client, "GET", "/api/v1/categories", params={"limit": 0})
    assert zero.status_code == 422
    assert zero.json()["error"]["field"] == "limit"

    negative = request(client, "GET", "/api/v1/categories", params={"skip": -1})
    assert negative.status_code == 422
    assert negative.json()["error"]["field"] == "skip"


def test_login_is_rate_limited_with_the_documented_headers(client: httpx.Client) -> None:
    """The bucket must exist and report itself; the ceiling is admin-managed, so it is read."""
    first = request(client, "POST", LOGIN, json={"identifier": ADMIN_EMAIL, "password": "x"})
    assert "x-ratelimit-limit" in first.headers
    limit = int(first.headers["x-ratelimit-limit"])
    assert limit >= 1

    # Burn the remaining budget on the same path, then expect a 429 with Retry-After.
    for _ in range(limit + 2):
        response = request(
            client, "POST", LOGIN, json={"identifier": ADMIN_EMAIL, "password": "x"}
        )
    assert response.status_code == 429, response.text
    assert response.json()["error"]["code"] == "RATE_LIMITED"
    assert "retry-after" in response.headers


def test_the_api_version_prefix_is_required(client: httpx.Client) -> None:
    """A path outside `/api/v1` is not a route; the body is Starlette's."""
    response = request(client, "GET", "/api/auth/login")
    assert response.status_code == 404
    assert response.json() == {"detail": "Not Found"}


def test_undeclared_debug_surfaces_do_not_exist(client: httpx.Client) -> None:
    """A cheap canary: nothing answers a debug or metrics path nobody declared."""
    for path in ("/metrics", "/debug", "/__debug__", "/api/v1/debug"):
        assert request(client, "GET", path).status_code == 404, path
    assert os.environ["API_BASE_URL"].startswith("http")

