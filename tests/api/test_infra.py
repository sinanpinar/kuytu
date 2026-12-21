"""Infrastructure: health, readiness, database, Redis, CORS and security headers."""

from __future__ import annotations

import os
from typing import Any
from urllib.parse import urlparse

import httpx
import redis
from sqlalchemy import text
from support import API_BASE_URL, request

WEB_BASE_URL = os.environ["WEB_BASE_URL"]
CORS_TEST_ORIGIN = os.environ["CORS_TEST_ORIGIN"]
API_SERVICE_HOST = os.environ["API_SERVICE_HOST"]


def test_health_endpoint(client: httpx.Client) -> None:
    response = request(client, "GET", "/health")
    assert response.status_code == 200
    assert response.json() == {"status": "healthy", "app": "kuytu"}


def test_ready_endpoint_reports_database_and_redis(client: httpx.Client) -> None:
    response = request(client, "GET", "/ready")
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["status"] == "healthy"
    assert body["database"] == "ok"
    assert body["redis"] == "ok"


def test_database_connection_is_alive(db: Any) -> None:
    assert db.execute(text("SELECT 1")).scalar_one() == 1


def test_schema_is_migrated(db: Any) -> None:
    """The API applies `backend/migrations/` on boot, so the database is at the script head.

    Since the cutover (ADR-069) `_sqlx_migrations` is the history and Alembic is gone: every
    embedded migration must be recorded with `success = 1`, and a row with `success = 0` means a
    migration was interrupted and the API refuses to serve. Reading the applied set instead of a
    hard-coded version means adding a migration never needs this test edited — a database that
    lags behind fails instead.
    """
    applied = db.execute(
        text("SELECT version, success FROM _sqlx_migrations ORDER BY version")
    ).all()
    assert applied, "the API never applied a migration"
    incomplete = [version for version, success in applied if not success]
    assert incomplete == [], f"migration(s) {incomplete} were left partially applied"

    # The baseline creates every table in one statement, so a present history with a missing table
    # would mean the recorded SQL is not what shipped.
    tables = db.execute(
        text("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE()")
    ).scalar_one()
    assert tables >= 40, f"only {tables} tables exist; the baseline creates 40 plus the history"


def test_redis_connection_is_alive(redis_client: redis.Redis) -> None:
    assert redis_client.ping() is True


def test_request_id_is_echoed(client: httpx.Client) -> None:
    response = request(client, "GET", "/health", headers={"X-Request-ID": "e2e-request-id"})
    assert response.headers["x-request-id"] == "e2e-request-id"


def test_invalid_request_id_is_replaced(client: httpx.Client) -> None:
    response = request(client, "GET", "/health", headers={"X-Request-ID": "bad id with spaces"})
    assert response.headers["x-request-id"] != "bad id with spaces"
    assert len(response.headers["x-request-id"]) == 36  # a UUID


def test_security_headers(client: httpx.Client) -> None:
    response = request(client, "GET", "/health")
    assert response.headers["x-content-type-options"] == "nosniff"
    assert response.headers["x-frame-options"] == "DENY"
    assert "content-security-policy" in response.headers
    assert response.headers["referrer-policy"] == "no-referrer"


def test_unknown_host_is_rejected(client: httpx.Client) -> None:
    """TrustedHostMiddleware keeps a spoofed Host header from reaching the app."""
    response = request(client, "GET", "/health", headers={"Host": "evil.example.com"})
    assert response.status_code == 400


def test_unknown_route_returns_404(client: httpx.Client) -> None:
    response = request(client, "GET", "/api/v1/does-not-exist")
    assert response.status_code == 404


def test_openapi_document_is_available_outside_production(client: httpx.Client) -> None:
    # `gen:api` reads this document; it stays on outside production even though the interactive
    # docs pages are off by default.
    response = request(client, "GET", "/openapi.json")
    assert response.status_code == 200
    assert "/api/v1/stories" in response.json()["paths"]


def test_interactive_docs_do_not_exist(client: httpx.Client) -> None:
    # The Rust server never mounted Swagger UI or ReDoc, so `DOCS_ENABLED` was removed (ADR-080).
    # These answers are a missing route, not a disabled one: there is nothing to re-enable.
    assert request(client, "GET", "/docs").status_code == 404
    assert request(client, "GET", "/redoc").status_code == 404


def test_the_strict_csp_covers_the_openapi_document(client: httpx.Client) -> None:
    """No response gets a relaxed policy.

    The Python build widened `script-src` for the docs consoles and therefore for
    `/openapi.json` too. With no console left there is no reason for the exception, and a test is
    what keeps it from creeping back.
    """
    response = request(client, "GET", "/openapi.json")
    assert response.status_code == 200
    csp = response.headers["content-security-policy"]
    assert csp.startswith("default-src 'none'")
    assert "unsafe-inline" not in csp


def test_cors_preflight_allows_the_web_origin(client: httpx.Client) -> None:
    response = request(
        client,
        "OPTIONS",
        "/api/v1/stories",
        headers={
            "Origin": CORS_TEST_ORIGIN,
            "Access-Control-Request-Method": "GET",
        },
    )
    assert response.status_code == 200
    assert response.headers["access-control-allow-origin"] == CORS_TEST_ORIGIN
    assert response.headers["access-control-allow-credentials"] == "true"


def test_cors_rejects_an_unlisted_origin(client: httpx.Client) -> None:
    response = request(
        client,
        "OPTIONS",
        "/api/v1/stories",
        headers={"Origin": "http://evil.example.com", "Access-Control-Request-Method": "GET"},
    )
    assert "access-control-allow-origin" not in response.headers


def test_web_reaches_the_api_through_the_bff() -> None:
    """The Next.js BFF must be able to call the API by its Compose service name."""
    with httpx.Client(base_url=WEB_BASE_URL, timeout=20.0) as web:
        response = web.get("/api/health")
    assert response.status_code == 200, response.text
    assert response.json().get("status") in {"ok", "healthy"}


def test_bff_login_sets_http_only_cookies() -> None:
    """End-to-end check that the web tier can authenticate against the API."""
    with httpx.Client(base_url=WEB_BASE_URL, timeout=20.0) as web:
        response = web.post(
            "/api/auth/login",
            json={
                "email": os.environ["E2E_ADMIN_EMAIL"],
                "password": os.environ["E2E_ADMIN_PASSWORD"],
            },
            headers={"Origin": WEB_BASE_URL},
        )

    assert response.status_code == 200, response.text
    assert response.json()["user"]["role"] == "admin"
    cookies = response.headers.get_list("set-cookie")
    assert any(cookie.startswith("kuytu_at=") and "HttpOnly" in cookie for cookie in cookies)
    assert any(cookie.startswith("kuytu_rt=") and "Path=/;" in cookie for cookie in cookies)
    # The tokens stay server-side: the body carries the user only.
    assert "access_token" not in response.text


def test_api_url_points_at_the_compose_service() -> None:
    assert urlparse(API_BASE_URL).hostname == API_SERVICE_HOST
