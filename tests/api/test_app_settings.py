"""Admin-managed platform settings: authorization, validation and live effect.

The SMTP relay is not part of this registry (ADR-056): its own tests live in
`test_integrations.py`. What is asserted here is that the platform payload cannot see an
integration row at all — the two surfaces share one table.
"""

from __future__ import annotations

from typing import Any

import httpx
import pytest
from sqlalchemy import text
from support import assert_error, request

from dbtools import create_session


def _clear_saved_relay_password() -> None:
    """Remove the stored SMTP secret; the API deliberately cannot unset one.

    `PUT /admin/integrations/smtp` keeps a saved secret when the field is blank, so "half
    configured" only means something when nothing is saved. A previous run of this file leaves a
    password behind, which is why the assertion below answered `200` on a reused stack (the same
    trap as the n8n webhook test, 2026-11-23).
    """
    with create_session() as session:
        session.execute(
            text("DELETE FROM settings WHERE service = 'smtp' AND setting_key = 'password'")
        )
        session.commit()


def _settings(client: httpx.Client, token: str) -> dict[str, Any]:
    response = request(client, "GET", "/api/v1/admin/settings", token=token)
    assert response.status_code == 200, response.text
    return {item["key"]: item for item in response.json()["settings"]}


def _update(client: httpx.Client, token: str, values: dict[str, Any]) -> httpx.Response:
    return request(
        client, "PUT", "/api/v1/admin/settings", token=token, json={"values": values}
    )



def test_settings_are_admin_only(client: httpx.Client, reader: dict[str, Any]) -> None:
    response = request(
        client, "GET", "/api/v1/admin/settings", token=reader["token"]
    )

    assert_error(response, 403, "FORBIDDEN")


def test_platform_payload_never_carries_the_relay(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The relay moved to Admin → Integrations (ADR-056); a regression would put a mail
    credential back behind a form that also edits payout minimums."""
    settings = _settings(client, admin["token"])

    assert {"AUTHOR_UNLOCK_SHARE_PERCENT", "RATE_LIMIT_LOGIN_PER_MINUTE"} <= set(settings)
    assert settings["AUTHOR_UNLOCK_SHARE_PERCENT"]["group"] == "monetization"
    assert settings["AUTHOR_UNLOCK_SHARE_PERCENT"]["value"] == "70"

    for gone in (
        "EMAIL_BACKEND",
        "SMTP_HOST",
        "SMTP_PORT",
        "SMTP_USER",
        "SMTP_PASSWORD",
        "SMTP_FROM_EMAIL",
    ):
        assert gone not in settings, f"{gone} belongs to the SMTP integration, not this registry"

    # The policy around a code is still a platform setting.
    assert settings["EMAIL_VERIFICATION_REQUIRED"]["group"] == "email"


def test_invalid_and_cross_field_values_are_refused(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    assert_error(
        _update(client, admin["token"], {"AUTHOR_UNLOCK_SHARE_PERCENT": "120"}),
        422,
        "VALIDATION_ERROR",
    )
    assert_error(
        _update(client, admin["token"], {"EMAIL_VERIFY_CODE_TTL_MINUTES": "0"}),
        422,
        "VALIDATION_ERROR",
    )
    assert_error(
        _update(
            client,
            admin["token"],
            {"MINIMUM_TIP_COINS": "50", "MAXIMUM_TIP_COINS": "10"},
        ),
        422,
        "VALIDATION_ERROR",
    )
    assert_error(
        _update(client, admin["token"], {"NOT_A_SETTING": "1"}),
        422,
        "VALIDATION_ERROR",
    )
    # A retired relay key is not silently accepted either.
    assert_error(
        _update(client, admin["token"], {"EMAIL_BACKEND": "smtp"}),
        422,
        "VALIDATION_ERROR",
    )


def test_a_change_applies_immediately_and_can_be_reset(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    try:
        response = _update(
            client,
            admin["token"],
            {"PAGINATION_MAX_LIMIT": "5", "PAGINATION_DEFAULT_LIMIT": "5"},
        )
        assert response.status_code == 200, response.text

        assert_error(
            request(client, "GET", "/api/v1/stories", params={"limit": 10}),
            422,
            "VALIDATION_ERROR",
        )
        assert request(client, "GET", "/api/v1/stories").status_code == 200
    finally:
        _update(
            client,
            admin["token"],
            {"PAGINATION_MAX_LIMIT": None, "PAGINATION_DEFAULT_LIMIT": None},
        )

    assert request(client, "GET", "/api/v1/stories", params={"limit": 100}).status_code == 200
    assert _settings(client, admin["token"])["PAGINATION_MAX_LIMIT"]["value"] == "100"


# ── Relay completeness (the rule is enforced where the relay is entered) ──
def test_smtp_with_a_user_requires_a_password(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """Half a relay configuration must be refused where it is entered.

    The live failure this covers: a relay with a username and no saved password was accepted,
    so every verification mail died with 535 while the panel reported SMTP as configured
    (ADR-056). Since the cutover this is asserted over HTTP: `PUT /admin/integrations/smtp`
    validates before it writes, so a refused payload leaves the integration untouched — which is
    exactly why the suite can prove the rule without configuring a relay.
    """
    relay = {
        # `enabled` is what arms the rule: a saved-but-disabled relay is allowed to be incomplete,
        # an *enabled* one is not (that is the failure ADR-056 fixed).
        "enabled": True,
        "host": "smtp.example.org",
        "port": 587,
        "username": "relay-user",
        "from_email": "noreply@example.org",
    }

    def update(**overrides: Any) -> httpx.Response:
        return request(
            client,
            "PUT",
            "/api/v1/admin/integrations/smtp",
            token=admin["token"],
            json={**relay, **overrides},
        )

    _clear_saved_relay_password()

    try:
        half_configured = update(password="")
        assert_error(half_configured, 422, "VALIDATION_ERROR")
        assert half_configured.json()["error"]["field"] == "password"

        # No host is refused for the same reason: the relay cannot be enabled without one.
        assert_error(update(host="", password="relay-secret"), 422, "VALIDATION_ERROR")
    finally:
        # Never leave an enabled `smtp.example.org` behind: every later verification mail would
        # fail against it, which cost twenty-six unrelated specs on a reused stack.
        request(
            client,
            "PUT",
            "/api/v1/admin/integrations/smtp",
            token=admin["token"],
            json={"enabled": False},
        )


def test_email_test_endpoint_is_admin_only(
    client: httpx.Client, reader: dict[str, Any]
) -> None:
    response = request(
        client,
        "POST",
        "/api/v1/admin/integrations/smtp/test-email",
        token=reader["token"],
    )

    assert_error(response, 403, "FORBIDDEN")


def test_email_test_refuses_an_incomplete_configuration(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """No message leaves the server and the admin gets a reason, not a silent ``delivered:false``."""
    token = admin["token"]
    integrations = request(client, "GET", "/api/v1/admin/integrations", token=token)
    assert integrations.status_code == 200, integrations.text
    smtp = next(item for item in integrations.json() if item["service"] == "smtp")
    if smtp["enabled"]:
        # A live relay is configured: the 409 path cannot be reached without rewriting that
        # configuration, and writing a test profile would disable real mail for the instance.
        pytest.skip("SMTP is enabled on this stack; the not-configured path needs it off")

    assert_error(
        request(client, "POST", "/api/v1/admin/integrations/smtp/test-email", token=token),
        409,
        "EMAIL_NOT_CONFIGURED",
    )

