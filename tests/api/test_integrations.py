"""Authorization and response-shape checks for integration settings."""

from __future__ import annotations

from typing import Any

import httpx
from support import assert_error, request


def test_integration_settings_are_admin_only(
    client: httpx.Client, reader: dict[str, Any]
) -> None:
    response = request(
        client,
        "GET",
        "/api/v1/admin/integrations",
        token=reader["token"],
    )

    assert_error(response, 403, "FORBIDDEN")


def test_admin_response_never_contains_plaintext_secrets(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    response = request(
        client,
        "GET",
        "/api/v1/admin/integrations",
        token=admin["token"],
    )

    assert response.status_code == 200, response.text
    settings = {item["service"]: item for item in response.json()}
    assert set(settings) == {"n8n", "nowpayments", "smtp", "umami"}
    for item in settings.values():
        for secret in ("api_key", "webhook_secret", "password"):
            assert set(item[secret]) == {"configured", "masked"}
            assert "value" not in item[secret]
    # The relay's own fields are reported without the credential.
    assert "password" in settings["smtp"]
    assert settings["smtp"]["password"]["configured"] in {True, False}
    # Analytics has no secret at all: the website id is public and ships inside the page.
    umami = settings["umami"]
    assert umami["api_key"]["configured"] is False
    assert umami["webhook_secret"]["configured"] is False
    assert "website_id" in umami
    assert "collect_url" in umami


def test_platform_settings_never_expose_an_integration_row(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The two setting surfaces share a table now, so the boundary has to be a test (ADR-049).

    `GET /admin/settings` answers the platform registry — rate limits, monetization, code policy.
    The integrations live in the same table under their own `service`, and a merge that forgot its
    `service = 'app'` filter would either leak an integration secret into the general settings
    payload or let an admin create a key that collides with one. This asserts the boundary from the
    outside, which is the only place it can be observed.
    """
    settings = request(client, "GET", "/api/v1/admin/settings", token=admin["token"])
    assert settings.status_code == 200, settings.text
    keys = {item["key"] for item in settings.json()["settings"]}

    integrations = request(client, "GET", "/api/v1/admin/integrations", token=admin["token"])
    assert integrations.status_code == 200, integrations.text

    # No integration-only key may appear in the platform payload, and the automation mode stays
    # owned by its own console rather than becoming an editable platform setting.
    for leaked in (
        "api_key",
        "webhook_secret",
        "password",
        "host",
        "base_url",
        "store_id",
        "webhook_story_submitted",
        "AUTOMATION_MODE",
        # The relay moved to its own integration (ADR-056): none of it may come back here.
        "EMAIL_BACKEND",
        "SMTP_HOST",
        "SMTP_PORT",
        "SMTP_USER",
        "SMTP_PASSWORD",
        "SMTP_FROM_EMAIL",
    ):
        assert leaked not in keys

    # And the split is real, not just a naming coincidence: the payload carries platform keys.
    assert "RATE_LIMIT_GENERAL_PER_MINUTE" in keys
