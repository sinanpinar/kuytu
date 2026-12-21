"""Helpers for the HTTP test-suite.

The tests run inside the Compose network and talk to the *running* stack over real HTTP
(``API_BASE_URL``); nothing here stubs the application. Redis and MySQL are reached directly
only to verify side effects that are not visible over HTTP yet (cache keys, rate-limit
buckets, persisted rows).
"""

from __future__ import annotations

import os
import uuid
from typing import Any

import httpx

API_BASE_URL = os.environ["API_BASE_URL"]
ADMIN_EMAIL = os.environ["E2E_ADMIN_EMAIL"]
ADMIN_PASSWORD = os.environ["E2E_ADMIN_PASSWORD"]
E2E_PASSWORD = os.environ["E2E_PASSWORD"]
E2E_EMAIL_DOMAIN = os.environ["E2E_EMAIL_DOMAIN"]

# Every row created by the suite carries this prefix so cleanup can find it again.
E2E_PREFIX = "e2e_"
PASSWORD = E2E_PASSWORD

# ── The n8n integration, as a test fixture ─────────────────────────────────
#
# `PUT /admin/integrations/n8n` refuses to enable the integration while a required field is empty
# (base_url, api_key, webhook_secret and one URL per route). On a laptop `seed-test-stack.sh` copies
# the configured row from the development stack, so those fields arrive pre-filled; on a CI runner
# there is no development stack and the copy step correctly finds nothing, which left the outbox
# specs failing with 422 "missing required settings: api_key".
#
# A test must not depend on the machine it runs on, so the suite brings its own values. Every target
# is a port nothing listens on: an event written by a test must never reach a real endpoint.
UNREACHABLE_WEBHOOK = "http://127.0.0.1:1/e2e-outbox"
N8N_ROUTES = (
    "story_submitted",
    "chapter_submitted",
    "report_created",
    "user_report_threshold",
    "story_generation_requested",
)
N8N_TEST_SETTINGS: dict[str, Any] = {
    "base_url": "http://127.0.0.1:1/n8n",
    "api_key": "e2e_api_key",
    "webhook_secret": "e2e_outbox_secret",
    "webhook_urls": {route: UNREACHABLE_WEBHOOK for route in N8N_ROUTES},
}



def unique(prefix: str = "e2e") -> str:
    """A short, unique, username-safe token for emails, usernames and slugs."""
    return f"{prefix}_{uuid.uuid4().hex[:12]}"


def auth(token: str) -> dict[str, str]:
    """Authorization header for a bearer token."""
    return {"Authorization": f"Bearer {token}"}


def request(  # noqa: PLR0913 — one keyword per optional HTTP detail is the point
    client: httpx.Client,
    method: str,
    path: str,
    *,
    token: str | None = None,
    json: Any | None = None,
    params: dict[str, Any] | None = None,
    headers: dict[str, str] | None = None,
) -> httpx.Response:
    """Perform one API call, adding the bearer token when given."""
    all_headers = dict(headers or {})
    if token:
        all_headers.update(auth(token))
    return client.request(method, path, json=json, params=params, headers=all_headers)


def status_of(client: httpx.Client, method: str, path: str, **kwargs: Any) -> int:
    """Status code only — handy for the role/authorization matrices."""
    return request(client, method, path, **kwargs).status_code


def start_registration(
    client: httpx.Client,
    *,
    prefix: str = "e2e",
    password: str = PASSWORD,
    **overrides: Any,
) -> dict[str, Any]:
    """Start a sign-up and return the pending registration plus the code it mailed.

    Registration is two steps (ADR-020): this call writes nothing but a Redis entry, so the
    returned ``registration_id`` and code are what ``register`` finishes. The code comes back in
    the response outside production only (ADR-023) — that is what lets the suite run without a
    mailbox.
    """
    handle = unique(prefix)
    email = f"{handle}@{E2E_EMAIL_DOMAIN}"
    payload: dict[str, Any] = {
        "username": handle,
        "email": email,
        "password": password,
        "accept_terms": True,
        "display_name": handle,
        **overrides,
    }
    response = request(client, "POST", "/api/v1/auth/register", json=payload)
    assert response.status_code == 202, response.text
    body = response.json()
    assert body.get("verification_code"), "a development response must carry the code"
    return {
        "registration_id": body["registration_id"],
        "code": body["verification_code"],
        "email": email,
        "username": handle,
        "password": password,
        "payload": payload,
    }


def register(
    client: httpx.Client,
    *,
    prefix: str = "e2e",
    password: str = PASSWORD,
    **overrides: Any,
) -> dict[str, Any]:
    """Register a fresh account (both steps) and return its tokens plus identity."""
    pending = start_registration(
        client, prefix=prefix, password=password, **overrides
    )
    response = request(
        client,
        "POST",
        "/api/v1/auth/register/confirm",
        json={"registration_id": pending["registration_id"], "code": pending["code"]},
    )
    assert response.status_code == 201, response.text
    body = response.json()
    return {
        "id": body["user"]["id"],
        "username": pending["username"],
        "email": pending["email"],
        "password": pending["password"],
        "token": body["access_token"],
        "refresh_token": body["refresh_token"],
        "role": body["user"]["role"],
    }


def login(client: httpx.Client, identifier: str, password: str) -> httpx.Response:
    """Login with an email address or a username (unfiltered so failure cases can assert)."""
    return request(
        client,
        "POST",
        "/api/v1/auth/login",
        json={"identifier": identifier, "password": password},
    )


def login_tokens(client: httpx.Client, identifier: str, password: str) -> dict[str, Any]:
    """Login and return ``{access_token, refresh_token, user}``."""
    response = login(client, identifier, password)
    assert response.status_code == 200, response.text
    return response.json()


def error_code(response: httpx.Response) -> str | None:
    """Extract ``error.code`` from the standard error envelope."""
    try:
        payload = response.json()
    except ValueError:
        return None
    if isinstance(payload, dict) and isinstance(payload.get("error"), dict):
        return payload["error"].get("code")
    return None


def assert_error(response: httpx.Response, status: int, code: str | None = None) -> None:
    """Assert the status and (optionally) the machine-readable error code."""
    assert response.status_code == status, f"{response.status_code} != {status}: {response.text}"
    if code is not None:
        assert error_code(response) == code, f"{error_code(response)} != {code}: {response.text}"


def with_service_key(
    client: httpx.Client, method: str, path: str, key: str, **kwargs: Any
) -> httpx.Response:
    """One request carrying ``X-Service-Key`` — the real machine-credential path.

    Shared by every module that drives a machine credential, so the header name exists once.
    """
    headers = dict(kwargs.pop("headers", None) or {})
    headers["X-Service-Key"] = key
    return request(client, method, path, headers=headers, **kwargs)


def assert_forbidden(response: httpx.Response, scope: str | None = None) -> None:
    """Assert a scope refusal, naming the scope that should have been required.

    ``scope`` is documentation: the refusal itself is deliberately identical for every scope, so
    the message is the only place that records which permission was missing.
    """
    expected = f" (needs {scope})" if scope else ""
    assert response.status_code == 403, f"expected 403 for{expected}: {response.text}"
    assert error_code(response) == "FORBIDDEN", f"expected FORBIDDEN{expected}: {response.text}"


def create_story(client: httpx.Client, token: str, **overrides: Any) -> dict[str, Any]:
    """Create a draft story owned by ``token``."""
    payload: dict[str, Any] = {"title": unique("e2e_story"), "description": "Test story"}
    payload.update(overrides)
    response = request(client, "POST", "/api/v1/stories", token=token, json=payload)
    assert response.status_code == 201, response.text
    return response.json()


def create_chapter(
    client: httpx.Client, token: str, story_id: int, **overrides: Any
) -> dict[str, Any]:
    """Add a chapter to a story owned by ``token``."""
    payload: dict[str, Any] = {
        "title": f"Chapter {unique('ch')}",
        "content": "First sentence of the chapter. Second sentence follows here.",
    }
    payload.update(overrides)
    response = request(
        client, "POST", f"/api/v1/stories/{story_id}/chapters", token=token, json=payload
    )
    assert response.status_code == 201, response.text
    return response.json()


def submit_story(client: httpx.Client, token: str, story_id: int) -> dict[str, Any]:
    """Submit a draft for review."""
    response = request(client, "POST", f"/api/v1/stories/{story_id}/submit", token=token)
    assert response.status_code == 200, response.text
    return response.json()


def submit_chapter(
    client: httpx.Client, token: str, story_id: int, chapter_id: int
) -> dict[str, Any]:
    """Submit a single chapter of an already published story for review."""
    response = request(
        client,
        "POST",
        f"/api/v1/stories/{story_id}/chapters/{chapter_id}/submit",
        token=token,
    )
    assert response.status_code == 200, response.text
    return response.json()


def publish_story(
    client: httpx.Client, author_token: str, admin_token: str, **overrides: Any
) -> dict[str, Any]:
    """Create a story with one chapter, submit it and approve it (moderator flow)."""
    story = create_story(client, author_token, **overrides)
    chapter = create_chapter(client, author_token, story["id"])
    submit_story(client, author_token, story["id"])
    response = request(
        client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", token=admin_token
    )
    assert response.status_code == 200, response.text
    return {"story": response.json(), "chapter": chapter}


def make_moderator(client: httpx.Client, admin_token: str, user: dict[str, Any]) -> dict[str, Any]:
    """Promote an account to moderator and return fresh tokens (the role lives in the JWT)."""
    response = set_role(client, admin_token, user["id"], "moderator")
    assert response.status_code == 200, response.text
    tokens = login_tokens(client, user["email"], user["password"])
    return {**user, "token": tokens["access_token"], "refresh_token": tokens["refresh_token"]}


def set_role(client: httpx.Client, admin_token: str, user_id: int, role: str) -> httpx.Response:
    """Admin-only role assignment (unfiltered so tests can assert refusals)."""
    return request(
        client,
        "PATCH",
        f"/api/v1/admin/users/{user_id}/role",
        token=admin_token,
        json={"role": role},
    )
