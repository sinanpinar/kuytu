"""Ad delivery, Redis-buffered counters and the admin campaign workflow."""

from __future__ import annotations

import uuid
from typing import Any

import httpx
import redis
from sqlalchemy import text

from support import assert_error, register, request, unique


def _campaign(client: httpx.Client, admin: dict[str, Any], placement_id: int) -> dict[str, Any]:
    created = request(
        client,
        "POST",
        "/api/v1/admin/ad-campaigns",
        token=admin["token"],
        json={
            "title": unique("e2e_campaign"),
            "placement_id": placement_id,
            "target_url": "https://kuytu.dev/promo",
            "text_html": "<p>Sponsored reading</p>",
            "impression_limit": 0,
            "click_limit": 0,
            "is_active": True,
        },
    )
    assert created.status_code == 201, created.text
    return created.json()


def _placement(client: httpx.Client, admin: dict[str, Any], location: str) -> dict[str, Any]:
    placements = request(client, "GET", "/api/v1/admin/ad-placements", token=admin["token"])
    assert placements.status_code == 200, placements.text
    found = next((p for p in placements.json() if p["location"] == location), None)
    assert found is not None, f"the default {location} placement must exist after the migration"
    return found


def _header_placement(client: httpx.Client, admin: dict[str, Any]) -> dict[str, Any]:
    return _placement(client, admin, "header")


def test_only_admins_manage_placements_and_campaigns(
    client: httpx.Client, admin: dict[str, Any], reader: dict[str, Any], db: Any
) -> None:
    placement = _header_placement(client, admin)
    payload = {
        "title": unique("e2e_campaign"),
        "placement_id": placement["id"],
        "target_url": "https://kuytu.dev/promo",
        "text_html": "<p>Ad</p>",
    }
    assert_error(
        request(client, "POST", "/api/v1/admin/ad-campaigns", token=reader["token"], json=payload),
        403,
        "FORBIDDEN",
    )
    assert_error(
        request(client, "GET", "/api/v1/admin/ad-placements", token=reader["token"]),
        403,
        "FORBIDDEN",
    )
    # There is no DELETE for a placement, so the row this spec proves can be created is removed
    # directly. Without that it stayed in a shared database for ever, one more `sidebar` per run,
    # and `GET /ads/slots` answered a duplicate entry for the same location (ADR-130).
    name = unique("e2e_place")
    try:
        created = request(
            client,
            "POST",
            "/api/v1/admin/ad-placements",
            token=admin["token"],
            json={"name": name, "location": "sidebar"},
        )
        assert created.status_code == 201, created.text
    finally:
        db.execute(text("DELETE FROM ad_placements WHERE name = :name"), {"name": name})
        db.commit()
    # Placement names are lowercase slugs.
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/admin/ad-placements",
            token=admin["token"],
            json={"name": "E2E Bad Name", "location": "sidebar"},
        ),
        422,
        "VALIDATION_ERROR",
    )


def test_campaign_validation(client: httpx.Client, admin: dict[str, Any]) -> None:
    placement = _header_placement(client, admin)
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/admin/ad-campaigns",
            token=admin["token"],
            json={
                "title": unique("e2e_campaign"),
                "placement_id": 999_999_999,
                "target_url": "https://kuytu.dev",
                "text_html": "<p>x</p>",
            },
        ),
        404,
        "NOT_FOUND",
    )
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/admin/ad-campaigns",
            token=admin["token"],
            json={
                "title": unique("e2e_campaign"),
                "placement_id": placement["id"],
                "target_url": "javascript:alert(1)",
                "text_html": "<p>x</p>",
            },
        ),
        422,
        "VALIDATION_ERROR",
    )
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/admin/ad-campaigns",
            token=admin["token"],
            json={
                "title": unique("e2e_campaign"),
                "placement_id": placement["id"],
                "target_url": "https://kuytu.dev",
                "text_html": "<p>x</p>",
                "starts_at": "2026-06-01T00:00:00Z",
                "ends_at": "2026-05-01T00:00:00Z",
            },
        ),
        422,
        "VALIDATION_ERROR",
    )

def test_a_campaign_can_be_paused_and_resumed(
    client: httpx.Client, admin: dict[str, Any], reader: dict[str, Any]
) -> None:
    """`PATCH /admin/ad-campaigns/{id}` is the only way to switch a campaign off.

    The admin page could create a campaign and never stop it: the endpoint existed but nothing
    reached it. Pausing must take it out of delivery, resuming must put it back.
    """
    placement = _header_placement(client, admin)
    # Pause every other campaign so delivery is deterministic for this test.
    existing = request(
        client, "GET", "/api/v1/admin/ad-campaigns", params={"limit": 100}, token=admin["token"]
    ).json()
    for other in existing:
        if other["is_active"]:
            request(
                client,
                "PATCH",
                f"/api/v1/admin/ad-campaigns/{other['id']}",
                token=admin["token"],
                json={"is_active": False},
            )
    campaign = _campaign(client, admin, placement["id"])

    def delivered_ids() -> list[int]:
        response = request(client, "GET", "/api/v1/ads", params={"placement": "header", "limit": 5})
        assert response.status_code == 200, response.text
        return [ad["campaign_id"] for ad in response.json()]

    assert campaign["id"] in delivered_ids()

    paused = request(
        client,
        "PATCH",
        f"/api/v1/admin/ad-campaigns/{campaign['id']}",
        token=admin["token"],
        json={"is_active": False},
    )
    assert paused.status_code == 200, paused.text
    assert paused.json()["is_active"] is False
    assert campaign["id"] not in delivered_ids()

    resumed = request(
        client,
        "PATCH",
        f"/api/v1/admin/ad-campaigns/{campaign['id']}",
        token=admin["token"],
        json={"is_active": True},
    )
    assert resumed.status_code == 200, resumed.text
    assert resumed.json()["is_active"] is True
    assert campaign["id"] in delivered_ids()

    # Only an admin may flip it.
    assert_error(
        request(
            client,
            "PATCH",
            f"/api/v1/admin/ad-campaigns/{campaign['id']}",
            token=reader["token"],
            json={"is_active": False},
        ),
        403,
        "FORBIDDEN",
    )


def test_delivery_counts_impressions_in_redis_and_flushes_them(
    client: httpx.Client, admin: dict[str, Any], redis_client: redis.Redis
) -> None:
    placement = _header_placement(client, admin)
    # Pause every other campaign so this test sees its own creative deterministically.
    existing = request(
        client, "GET", "/api/v1/admin/ad-campaigns", params={"limit": 100}, token=admin["token"]
    ).json()
    for other in existing:
        if other["is_active"]:
            request(
                client,
                "PATCH",
                f"/api/v1/admin/ad-campaigns/{other['id']}",
                token=admin["token"],
                json={"is_active": False},
            )
    campaign = _campaign(client, admin, placement["id"])

    delivered = request(client, "GET", "/api/v1/ads", params={"placement": "header", "limit": 1})
    assert delivered.status_code == 200, delivered.text
    ads = delivered.json()
    assert [ad["campaign_id"] for ad in ads] == [campaign["id"]]
    assert ads[0]["target_url"].startswith("https://")
    assert "<script" not in ads[0]["text_html"]

    # The buffered counters are a Redis contract, not an implementation detail: the keys are
    # `ad_impressions:{campaign}` / `ad_clicks:{campaign}` and both implementations must agree
    # (ADR-069). Reading Redis directly keeps this assertion black-box.
    assert int(redis_client.get(f"ad_impressions:{campaign['id']}") or 0) >= 1

    clicked = request(client, "POST", f"/api/v1/ads/{campaign['id']}/click")
    assert clicked.status_code == 202, clicked.text
    assert int(redis_client.get(f"ad_clicks:{campaign['id']}") or 0) >= 1

    flushed = request(client, "POST", "/api/v1/admin/ads/flush", token=admin["token"])
    assert flushed.status_code == 200, flushed.text
    assert flushed.json()["impressions_flushed"] >= 1
    assert flushed.json()["clicks_flushed"] >= 1

    stored = request(
        client, "GET", "/api/v1/admin/ad-campaigns", params={"limit": 100}, token=admin["token"]
    ).json()
    row = next(item for item in stored if item["id"] == campaign["id"])
    assert row["impressions_count"] >= 1
    assert row["clicks_count"] >= 1

    assert_error(request(client, "POST", "/api/v1/ads/999999999/click"), 404, "NOT_FOUND")


def test_ad_subscribers_receive_no_ads(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A coin-paid subscription hides ads: `GET /ads` answers 204 for that viewer."""
    plan = request(
        client,
        "POST",
        "/api/v1/admin/subscription-plans",
        token=admin["token"],
        json={
            "name": unique("e2e_adfree"),
            "price": 50,
            "duration_days": 30,
        },
    ).json()

    user = register(client, prefix="e2e_subscriber")
    request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=user["token"],
        json={"coins": 100, "idempotency_key": uuid.uuid4().hex},
    )

    subscribed = request(
        client,
        "POST",
        "/api/v1/subscriptions",
        token=user["token"],
        json={"plan_id": plan["id"], "idempotency_key": uuid.uuid4().hex},
    )
    assert subscribed.status_code == 201, subscribed.text

    response = request(client, "GET", "/api/v1/ads", token=user["token"])
    assert response.status_code == 204
    assert response.content == b""

def test_a_slot_switched_off_stops_serving(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """`is_active` on a placement is enforced, not merely stored (ADR-129).

    Before this, an operator could switch a slot off in the panel and watch it keep serving: the
    column existed, the PATCH endpoint existed, and nothing read it. The answer must be `204` —
    *do not advertise to this viewer* — and not `200 []`, because an empty list tells the client to
    fall back to the third-party network, which is exactly what an operator switching a slot off
    wants to stop.
    """
    placement = _header_placement(client, admin)
    assert placement["location"] == "header"

    def patch(body: dict[str, Any]) -> httpx.Response:
        return request(
            client,
            "PATCH",
            f"/api/v1/admin/ad-placements/{placement['id']}",
            token=admin["token"],
            json=body,
        )

    try:
        off = patch({"is_active": False})
        assert off.status_code == 200, off.text
        assert off.json()["is_active"] is False
        delivered = request(client, "GET", "/api/v1/ads", params={"placement": "header"})
        assert delivered.status_code == 204, delivered.text
    finally:
        on = patch({"is_active": True})
        assert on.status_code == 200, on.text
        assert on.json()["is_active"] is True


def test_a_slot_carries_its_network_and_zone(client: httpx.Client, admin: dict[str, Any]) -> None:
    """Provider and zones are edited in the panel, and the server builds the frame URL (ADR-129)."""
    placement = _header_placement(client, admin)

    def patch(body: dict[str, Any]) -> httpx.Response:
        return request(
            client,
            "PATCH",
            f"/api/v1/admin/ad-placements/{placement['id']}",
            token=admin["token"],
            json=body,
        )

    try:
        saved = patch(
            {"provider": "exoclick", "zone_id": "6116966", "zone_id_mobile": "6116967"}
        )
        assert saved.status_code == 200, saved.text
        body = saved.json()
        assert body["provider"] == "exoclick"
        assert body["zone_id"] == "6116966"
        assert body["zone_id_mobile"] == "6116967"

        # The public list hands the client absolute URLs, so nothing on the client knows a provider.
        slots = request(client, "GET", "/api/v1/ads/slots")
        assert slots.status_code == 200, slots.text
        header = next((s for s in slots.json() if s["location"] == "header"), None)
        assert header is not None, "a configured slot must appear"
        assert header["provider"] == "exoclick"
        # Two boxes, and the slot declares both so the client reserves the right one (ADR-131).
        assert header["width"] == 728 and header["height"] == 90
        # ADR-133 moved the phone box to 300×250: the size the vendor's mobile banner publishes and
        # the size the operator's existing phone zones carry.
        assert header["width_mobile"] == 300 and header["height_mobile"] == 250
        assert header["src"] == (
            "https://a.magsrv.com/iframe.php?idzone=6116966&size=728x90"
        )
        # The phone URL is built from the **narrow** box: the vendor answers the size it is asked
        # for, so asking a 300×250 zone for a 728×90 creative returns nothing.
        assert header["src_mobile"] == (
            "https://a.magsrv.com/iframe.php?idzone=6116967&size=300x250"
        )
        # The header is a two-box placement, so it declares no middle step (ADR-135).
        assert header["src_mid"] is None
        assert header["width_mid"] is None
        assert header["wide_min_viewport"] == 0

        # An unknown provider is refused at write time and names the field.
        assert_error(patch({"provider": "not-a-network"}), 422, "VALIDATION_ERROR")
        # A zone that the provider cannot use is refused too, rather than stored and silently
        # rendering nothing.
        assert_error(patch({"zone_id": "not-numeric"}), 422, "VALIDATION_ERROR")
    finally:
        cleared = patch({"provider": None, "zone_id": None, "zone_id_mobile": None})
        assert cleared.status_code == 200, cleared.text
        assert cleared.json()["provider"] is None
        remaining = request(client, "GET", "/api/v1/ads/slots")
        assert remaining.status_code == 200
        assert not [s for s in remaining.json() if s["location"] == "header"]


def test_the_footer_slot_declares_its_wide_and_phone_boxes(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """A slot tells the client both boxes, and the phone URL is built from the narrow one (ADR-131).

    The vendor answers the size it is asked for, so a phone URL assembled from the wide box asks a
    300×250 zone for a 728×90 creative and gets nothing back. The footer is the placement that
    proves the wide boxes are not all one shape: the vendor documents a footer banner as a single
    900×250 rather than three 300×250s.
    """
    placement = _placement(client, admin, "footer")

    def patch(body: dict[str, Any]) -> httpx.Response:
        return request(
            client,
            "PATCH",
            f"/api/v1/admin/ad-placements/{placement['id']}",
            token=admin["token"],
            json=body,
        )

    try:
        saved = patch(
            {
                "provider": "exoclick",
                "zone_id": "6116966",
                "zone_id_mid": "6116968",
                "zone_id_mobile": "6116967",
            }
        )
        assert saved.status_code == 200, saved.text

        slots = request(client, "GET", "/api/v1/ads/slots")
        assert slots.status_code == 200, slots.text
        footer = next((s for s in slots.json() if s["location"] == "footer"), None)
        assert footer is not None, "a configured footer slot must appear"

        assert (footer["width"], footer["height"]) == (900, 250)
        assert footer["src"] == (
            "https://a.magsrv.com/iframe.php?idzone=6116966&size=900x250"
        )
        # The middle step of a 900 → 728 → 300 band (ADR-135): its own zone, its own box, its own URL.
        assert (footer["width_mid"], footer["height_mid"]) == (728, 90)
        assert footer["src_mid"] == (
            "https://a.magsrv.com/iframe.php?idzone=6116968&size=728x90"
        )
        # The phone box is the same everywhere, and its URL is built from it.
        assert (footer["width_mobile"], footer["height_mobile"]) == (300, 250)
        assert footer["src_mobile"] == (
            "https://a.magsrv.com/iframe.php?idzone=6116967&size=300x250"
        )
        # A tiered band carries no viewport floor; the container width alone picks the step.
        assert footer["wide_min_viewport"] == 0
    finally:
        cleared = patch(
            {"provider": None, "zone_id": None, "zone_id_mid": None, "zone_id_mobile": None}
        )
        assert cleared.status_code == 200, cleared.text
