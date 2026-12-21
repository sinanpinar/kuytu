"""Pytest fixtures for the Kuytu API test-suite.

Everything runs against the live Compose stack: ``client`` is a real HTTP client pointed at
the ``api`` service, and the direct MySQL/Redis handles exist only to verify side effects and
to clean up the ``e2e_`` fixtures afterwards.
"""

from __future__ import annotations

import hashlib
import json
import os
import secrets
import sys
import uuid
from collections.abc import Callable, Iterator
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

import httpx
import pytest
import redis
from sqlalchemy import text

sys.path.insert(0, str(Path(__file__).parent))

import dbtools  # noqa: E402 — the path above must exist first
from support import (  # noqa: E402 — the path above must exist first
    ADMIN_EMAIL,
    ADMIN_PASSWORD,
    API_BASE_URL,
    login_tokens,
    register,
    request as api_request,
)

DatabaseFixture = Any

#: Set to `1` to run the protocol-level tests against an implementation that does not share the
#: Python application package (the Rust API under migration, ADR-060). The fixtures that write
#: accounts or read application constants are then skipped: a conformance run mutates nothing,
#: so there is nothing to clean up and no bootstrap admin to log in as.
CONFORMANCE = os.environ.get("API_CONFORMANCE", "") == "1"


@pytest.fixture(scope="session")
def client() -> Iterator[httpx.Client]:
    """HTTP client for the API under test."""
    with httpx.Client(base_url=API_BASE_URL, timeout=30.0) as http:
        yield http


@pytest.fixture(scope="session")
def redis_client() -> Iterator[redis.Redis]:
    """Synchronous Redis handle, configured from the same environment as the application."""
    handle = dbtools.redis_client()
    try:
        handle.ping()
    except redis.RedisError as exc:  # pragma: no cover — infrastructure failure
        pytest.fail(f"Redis is not reachable: {exc}")
    yield handle
    handle.close()


@pytest.fixture(scope="session")
def db() -> Iterator[DatabaseFixture]:
    """Standalone SQLAlchemy session for persistence checks and cleanup."""
    session = dbtools.create_session()
    yield session
    session.close()


# ── Service accounts ──────────────────────────────────────────────────────
# Shared by every module that needs a machine credential: `test_service_keys.py` (the scope
# matrix) and `test_automation_mode.py` (the mode gate). The product has no endpoint for minting
# one, by design — `kuytu-admin create-service-account` is the only writer — so the fixture
# writes the same rows that command writes and then lets every assertion go through the real
# `X-Service-Key` authentication path.


def _hash_key(secret_part: str) -> str:
    """The digest `service_keys.key_hash` stores; the plaintext is returned once and never kept."""
    return hashlib.sha256(secret_part.encode()).hexdigest()


@pytest.fixture
def mint(db: DatabaseFixture) -> Iterator[Callable[..., dict[str, Any]]]:
    """Mint service accounts + keys directly, and remove them afterwards."""
    created: list[int] = []

    def _mint(
        *scopes: str,
        expires_at: datetime | None = None,
        active: bool = True,
        revoked: bool = False,
    ) -> dict[str, Any]:
        name = f"e2e_key_{uuid.uuid4().hex[:10]}"
        prefix = f"svc_{uuid.uuid4().hex[:8]}"
        secret_part = secrets.token_urlsafe(32)
        account_id = db.execute(
            text(
                "INSERT INTO service_accounts (name, scopes, is_active, description, created_at,"
                " updated_at) VALUES (:name, :scopes, :active, 'pytest scope matrix',"
                " UTC_TIMESTAMP(), UTC_TIMESTAMP())"
            ),
            {"name": name, "scopes": json.dumps(list(scopes)), "active": int(active)},
        ).lastrowid
        db.execute(
            text(
                "INSERT INTO service_keys (service_account_id, key_prefix, key_hash, label,"
                " expires_at, revoked_at, created_at, updated_at)"
                " VALUES (:account, :prefix, :hash, 'pytest', :expires, :revoked,"
                " UTC_TIMESTAMP(), UTC_TIMESTAMP())"
            ),
            {
                "account": account_id,
                "prefix": prefix,
                "hash": _hash_key(secret_part),
                "expires": expires_at,
                "revoked": datetime.now(UTC).replace(tzinfo=None) if revoked else None,
            },
        )
        db.commit()
        created.append(int(account_id))
        return {"id": int(account_id), "key": f"{prefix}_{secret_part}", "prefix": prefix}

    yield _mint

    db.rollback()
    for account_id in created:
        # Four tables name the account, and one of them only appears when a *machine* reviews:
        # `moderation_reviews.service_account_id` is written by the review engine, which no spec
        # reached until the automation-mode matrix did. Leaving it out made the teardown fail with
        # a foreign-key error after the specs had passed.
        db.execute(
            text("DELETE FROM moderation_notes WHERE service_account_id = :id"),
            {"id": account_id},
        )
        db.execute(
            text("DELETE FROM moderation_reviews WHERE service_account_id = :id"),
            {"id": account_id},
        )
        db.execute(
            text("UPDATE audit_log SET service_account_id = NULL WHERE service_account_id = :id"),
            {"id": account_id},
        )
        db.execute(
            text("DELETE FROM service_keys WHERE service_account_id = :id"), {"id": account_id}
        )
        db.execute(text("DELETE FROM service_accounts WHERE id = :id"), {"id": account_id})
    db.commit()


@pytest.fixture(autouse=True)
def clear_rate_limits(redis_client: redis.Redis) -> Iterator[None]:
    """Start every test with empty rate-limit buckets.

    The limiter is keyed by client IP + path, so all tests share buckets; without this reset a
    later test would see 429s caused by an earlier one. The rate-limit tests create their own
    burst and run inside a single test function.
    """
    keys = list(redis_client.scan_iter("ratelimit:*"))
    if keys:
        redis_client.delete(*keys)
    yield


@pytest.fixture(scope="session", autouse=True)
def quiet_registration_mail(request: pytest.FixtureRequest) -> Iterator[None]:
    """Keep the live SMTP relay out of the suite and let fixtures write without a mailbox.

    Every sign-up mails a verification code, and the suite creates ~90 accounts whose
    ``e2e_`` addresses do not exist. A disabled SMTP integration keeps those messages in the
    server log instead of a real relay (they are still sent by the application). The
    verification *policy* is switched off for the same reason: fixture accounts verify
    themselves through the dev-only code in the response, but an old-style unverified account
    would block unrelated write tests. ``test_auth`` re-enables it for the test that proves
    the gate works. The relay is restored afterwards through the admin API, which also
    invalidates the running API's settings cache.

    A conformance run (``API_CONFORMANCE=1``) creates no account, so there is no mailbox to
    quiet — and the fixtures are resolved lazily, because logging in against a partially
    implemented server is exactly what must not happen.
    """
    if CONFORMANCE:
        yield
        return

    client: httpx.Client = request.getfixturevalue("client")
    admin: dict[str, Any] = request.getfixturevalue("admin")

    def flag(values: dict[str, Any]) -> None:
        response = api_request(
            client,
            "PUT",
            "/api/v1/admin/settings",
            token=admin["token"],
            json={"values": values},
        )
        assert response.status_code == 200, response.text

    def relay(enabled: bool) -> None:
        response = api_request(
            client,
            "PUT",
            "/api/v1/admin/integrations/smtp",
            token=admin["token"],
            json={"enabled": enabled},
        )
        assert response.status_code == 200, response.text

    settings = api_request(client, "GET", "/api/v1/admin/settings", token=admin["token"])
    assert settings.status_code == 200, settings.text
    previous = {
        item["key"]: item["value"]
        for item in settings.json()["settings"]
        if item["key"] in {"EMAIL_VERIFICATION_REQUIRED"}
    }
    integrations = api_request(client, "GET", "/api/v1/admin/integrations", token=admin["token"])
    assert integrations.status_code == 200, integrations.text
    smtp_was_enabled = next(
        item["enabled"] for item in integrations.json() if item["service"] == "smtp"
    )

    flag({"EMAIL_VERIFICATION_REQUIRED": "false"})
    relay(False)
    yield
    if smtp_was_enabled:
        # Enabling a relay that was already enabled would fail validation on a stack whose
        # credentials were never copied (the test stack deliberately has none).
        relay(True)
    flag(previous)


@pytest.fixture(scope="session")
def admin(client: httpx.Client) -> dict[str, Any]:
    """Tokens of the bootstrap admin created by the ``test-admin`` Compose service."""
    tokens = login_tokens(client, ADMIN_EMAIL, ADMIN_PASSWORD)
    return {
        "token": tokens["access_token"],
        "refresh_token": tokens["refresh_token"],
        "id": tokens["user"]["id"],
        "email": ADMIN_EMAIL,
        "password": ADMIN_PASSWORD,
        "role": tokens["user"]["role"],
    }


@pytest.fixture(scope="session")
def author(client: httpx.Client) -> dict[str, Any]:
    """A regular account used as the author in read-only scenarios."""
    return register(client, prefix="e2e_author")


@pytest.fixture(scope="session")
def reader(client: httpx.Client) -> dict[str, Any]:
    """A second regular account, so tests can prove ownership checks."""
    return register(client, prefix="e2e_reader")


@pytest.fixture(scope="session")
def moderator(client: httpx.Client, admin: dict[str, Any]) -> dict[str, Any]:
    """An account promoted to moderator (role checks run against the database)."""
    from support import make_moderator

    return make_moderator(client, admin["token"], register(client, prefix="e2e_mod"))


@pytest.fixture(scope="session")
def published(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> dict[str, Any]:
    """One published story with one published chapter, readable by everyone."""
    from support import publish_story

    return publish_story(client, author["token"], admin["token"])


# The session-wide fixture sweep is not done here any more (ADR-070). It lived in
# `app/services/maintenance.py`, and the cutover made that file part of the retired Python tree.
# `scripts/run-tests.sh` now purges through the one remaining implementation —
# `kuytu-admin purge-e2e-data` — before the run and again afterwards, so a crashed run cannot
# leave rows behind for the next one either.

