"""The integration write contract: an enabled service must be complete, a disabled one may not."""

from __future__ import annotations

from typing import Any

import httpx
import pytest
from support import N8N_TEST_SETTINGS, assert_error, request


def _put(client: httpx.Client, token: str, service: str, body: dict[str, Any]) -> httpx.Response:
    return request(
        client,
        "PUT",
        f"/api/v1/admin/integrations/{service}",
        token=token,
        json=body,
    )


def _error_field(response: httpx.Response) -> str | None:
    """The `field` a 422 named, or None when the body carries none."""
    body = response.json()
    return body.get("error", {}).get("field")


SMTP_COMPLETE: dict[str, Any] = {
    "enabled": True,
    "host": "smtp.example.invalid",
    "port": 587,
    "username": "",
    "password": "",
    "from_email": "noreply@example.invalid",
}


@pytest.fixture(autouse=True)
def _leave_smtp_disabled(client: httpx.Client, admin: dict[str, Any]):
    """Every test here mutates the same row: switch the relay off again afterwards.

    The suite shares one stack, and an *enabled* SMTP integration with an unreachable host would
    make every later registration or password-reset spec attempt a real send.
    """
    yield
    _put(client, admin["token"], "smtp", {"enabled": False})


def test_enabled_smtp_requires_a_sender_address(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """Enabling without `from_email` is refused and the refusal names that field (B-87)."""
    body = dict(SMTP_COMPLETE, from_email="")
    response = _put(client, admin["token"], "smtp", body)

    assert_error(response, 422, "VALIDATION_ERROR")
    assert _error_field(response) == "from_email", response.text


def test_enabled_smtp_refuses_a_malformed_sender(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A bad address used to be stored and only failed at the first sign-up mail (B-87)."""
    body = dict(SMTP_COMPLETE, from_email="not-an-address")
    response = _put(client, admin["token"], "smtp", body)

    assert_error(response, 422, "VALIDATION_ERROR")
    assert _error_field(response) == "from_email", response.text



@pytest.mark.parametrize("port", [0, 70000])
def test_enabled_smtp_refuses_a_port_outside_the_range(
    client: httpx.Client, admin: dict[str, Any], port: int
) -> None:
    """The form sends 0 for an untouched field; it used to be stored and fail at send time."""
    body = dict(SMTP_COMPLETE, port=port)
    response = _put(client, admin["token"], "smtp", body)

    assert_error(response, 422, "VALIDATION_ERROR")
    assert _error_field(response) == "port", response.text


def test_disabled_smtp_saves_partial_values(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A disabled integration is a draft: the host is stored before the rest exists."""
    body = {
        "enabled": False,
        "host": "smtp.example.invalid",
        "port": 2525,
        "username": "",
        "password": "",
        "from_email": "",
    }
    response = _put(client, admin["token"], "smtp", body)

    assert response.status_code == 200, response.text
    saved = response.json()
    assert saved["enabled"] is False
    assert saved["host"] == "smtp.example.invalid"
    assert saved["port"] == 2525
    assert saved["from_email"] is None


def test_complete_smtp_enables(client: httpx.Client, admin: dict[str, Any]) -> None:
    """With every required value present the switch really flips."""
    response = _put(client, admin["token"], "smtp", SMTP_COMPLETE)

    assert response.status_code == 200, response.text
    saved = response.json()
    assert saved["enabled"] is True
    assert saved["from_email"] == "noreply@example.invalid"


def test_a_blank_secret_keeps_the_saved_one(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A secret is write-only: an empty field must not erase what is stored."""
    first = dict(SMTP_COMPLETE, password="s3cret-value")
    assert _put(client, admin["token"], "smtp", first).status_code == 200

    second = dict(SMTP_COMPLETE, password="")
    response = _put(client, admin["token"], "smtp", second)

    assert response.status_code == 200, response.text
    assert response.json()["password"]["configured"] is True


def test_enabled_n8n_names_the_missing_webhook(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """One missing route is named by its own field, so the panel can ring that input."""
    body: dict[str, Any] = dict(N8N_TEST_SETTINGS)
    body["enabled"] = True
    # A key that is absent from the payload keeps the stored value, so omitting one only looks
    # like "missing" on a database where it was never set. An earlier spec in the suite saves all
    # five routes, so the clear has to be explicit — otherwise this test passes alone and fails
    # in a full run (and on a fresh CI stack it would not fail at all).
    body["webhook_urls"] = {
        name: ("" if name == "story_submitted" else url)
        for name, url in N8N_TEST_SETTINGS["webhook_urls"].items()
    }

    response = _put(client, admin["token"], "n8n", body)

    assert_error(response, 422, "VALIDATION_ERROR")
    assert _error_field(response) == "webhook_story_submitted", response.text
