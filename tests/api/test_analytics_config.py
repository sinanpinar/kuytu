"""The public analytics configuration and the admin form that feeds it.

The tracker configuration is the one integration an anonymous visitor depends on: the page cannot
render the tag without it, and the content security policy is built from the same answer. That is
why it is public, and why these specs are written from the outside (ADR-083).
"""

from __future__ import annotations

from typing import Any, Iterator

import httpx
import pytest
from support import assert_error, request

WEBSITE_ID = "6b1f5f4c-0000-4000-8000-9c1d2e3f4a5b"


def read_config(client: httpx.Client) -> dict[str, Any]:
    response = request(client, "GET", "/api/v1/analytics/config")
    assert response.status_code == 200, response.text
    return response.json()


def read_umami(client: httpx.Client, token: str) -> dict[str, Any]:
    response = request(client, "GET", "/api/v1/admin/integrations", token=token)
    assert response.status_code == 200, response.text
    return next(item for item in response.json() if item["service"] == "umami")


def save_umami(client: httpx.Client, token: str, **payload: Any) -> httpx.Response:
    return request(
        client,
        "PUT",
        "/api/v1/admin/integrations/umami",
        token=token,
        json={"enabled": True, **payload},
    )


@pytest.fixture(scope="module", autouse=True)
def umami_restored(client: httpx.Client, admin: dict[str, Any]) -> Iterator[None]:
    """These specs write the real integration row, so the previous state is put back.

    The website id is not a secret, but it *is* operator configuration: a suite that left a fake
    tracker switched on would quietly stop the site measuring itself.
    """
    before = read_umami(client, admin["token"])

    yield

    request(
        client,
        "PUT",
        "/api/v1/admin/integrations/umami",
        token=admin["token"],
        json={
            "enabled": before["enabled"],
            "base_url": before["base_url"],
            "website_id": before["website_id"] or "",
            "collect_url": before["collect_url"] or "",
        },
    )


def test_the_config_is_public_and_secret_free(client: httpx.Client) -> None:
    response = request(client, "GET", "/api/v1/analytics/config")
    assert response.status_code == 200, response.text
    assert set(response.json()) == {"enabled", "script_url", "collect_url", "website_id"}
    # A visitor caching this for a minute is the point; a proxy caching it for a day is not.
    assert "max-age=60" in response.headers.get("cache-control", "")


def test_a_half_configured_integration_renders_nothing(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """Enabling without a website id is refused, so a tag can never ship that cannot report."""
    assert_error(save_umami(client, admin["token"], website_id=""), 422, "VALIDATION_ERROR")


def test_an_invalid_website_id_is_refused(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    assert_error(
        save_umami(client, admin["token"], website_id="not a website id"),
        422,
        "VALIDATION_ERROR",
    )


def test_an_invalid_collection_url_is_refused(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    assert_error(
        save_umami(client, admin["token"], website_id=WEBSITE_ID, collect_url="not-a-url"),
        422,
        "VALIDATION_ERROR",
    )


def test_cloud_serves_the_script_and_collects_on_the_gateway(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The bug this closes: the script host and the beacon host are two different origins."""
    saved = save_umami(
        client,
        admin["token"],
        base_url="https://cloud.umami.is",
        website_id=WEBSITE_ID,
    )
    assert saved.status_code == 200, saved.text

    config = read_config(client)
    assert config == {
        "enabled": True,
        "script_url": "https://cloud.umami.is/script.js",
        "collect_url": "https://gateway.umami.is",
        "website_id": WEBSITE_ID,
    }

    # An explicit collection URL wins — the escape hatch for a proxy in front of the collector.
    overridden = save_umami(
        client,
        admin["token"],
        base_url="https://cloud.umami.is",
        website_id=WEBSITE_ID,
        collect_url="https://collect.example.com/",
    )
    assert overridden.status_code == 200, overridden.text
    assert read_config(client)["collect_url"] == "https://collect.example.com"


def test_a_self_hosted_instance_collects_on_its_own_origin(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    saved = save_umami(
        client,
        admin["token"],
        base_url="https://stats.example.com/",
        website_id=WEBSITE_ID,
        collect_url="",
    )
    assert saved.status_code == 200, saved.text

    config = read_config(client)
    assert config["script_url"] == "https://stats.example.com/script.js"
    assert config["collect_url"] == "https://stats.example.com"


def test_disabling_the_integration_removes_the_tracker(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    saved = request(
        client,
        "PUT",
        "/api/v1/admin/integrations/umami",
        token=admin["token"],
        json={"enabled": False},
    )
    assert saved.status_code == 200, saved.text

    config = read_config(client)
    assert config == {
        "enabled": False,
        "script_url": None,
        "collect_url": None,
        "website_id": None,
    }
