"""The admin taxonomy (ADR-037): listing every category/tag and guarding deactivation.

Two things the public endpoints cannot do: show a record that was switched off (so it could never
be switched back on), and refuse to switch off a category a published story still links (which would
leave a 404 on that story's page).
"""

from __future__ import annotations

from typing import Any

import httpx
from support import (
    assert_error,
    create_story,
    publish_story,
    request,
    unique,
)

CATEGORIES = "/api/v1/admin/categories"
TAGS = "/api/v1/admin/tags"


def _new_category(client: httpx.Client, admin: dict[str, Any]) -> dict[str, Any]:
    slug = unique("e2e-tax").replace("_", "-")
    created = request(
        client,
        "POST",
        "/api/v1/categories",
        token=admin["token"],
        json={"name": f"E2E Taxonomy {slug}", "slug": slug},
    )
    assert created.status_code == 201, created.text
    return created.json()


def _new_tag(client: httpx.Client, admin: dict[str, Any]) -> dict[str, Any]:
    slug = unique("e2e-tag").replace("_", "-")
    created = request(
        client,
        "POST",
        "/api/v1/tags",
        token=admin["token"],
        json={"name": f"E2E Tag {slug}", "slug": slug},
    )
    assert created.status_code == 201, created.text
    return created.json()


def test_admin_lists_categories_and_tags_with_counts(
    client: httpx.Client, admin: dict[str, Any], reader: dict[str, Any]
) -> None:
    assert_error(request(client, "GET", CATEGORIES), 401, "UNAUTHORIZED")
    assert_error(request(client, "GET", CATEGORIES, token=reader["token"]), 403, "FORBIDDEN")

    response = request(client, "GET", CATEGORIES, token=admin["token"])
    assert response.status_code == 200, response.text
    rows = response.json()
    assert rows, "the seeded taxonomy must produce rows"
    assert {"id", "name", "slug", "is_active", "usage_count"} <= set(rows[0])
    assert response.headers["x-total-count"].isdigit()

    tags = request(client, "GET", TAGS, token=admin["token"])
    assert tags.status_code == 200, tags.text
    assert {"id", "name", "slug", "usage_count"} <= set(tags.json()[0])


def test_an_inactive_category_stays_visible_to_the_admin(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The row the public list hides must still be listed (and so reopenable) for an admin."""
    category = _new_category(client, admin)
    off = request(
        client,
        "PATCH",
        f"/api/v1/categories/{category['id']}",
        token=admin["token"],
        json={"is_active": False},
    )
    assert off.status_code == 200, off.text

    public = request(client, "GET", "/api/v1/categories", params={"limit": 100})
    assert category["id"] not in [row["id"] for row in public.json()]

    admin_rows = request(client, "GET", CATEGORIES, token=admin["token"], params={"limit": 100})
    listed = next(row for row in admin_rows.json() if row["id"] == category["id"])
    assert listed["is_active"] is False

    back = request(
        client,
        "PATCH",
        f"/api/v1/categories/{category['id']}",
        token=admin["token"],
        json={"is_active": True},
    )
    assert back.status_code == 200, back.text
    public_again = request(client, "GET", "/api/v1/categories", params={"limit": 100})
    assert category["id"] in [row["id"] for row in public_again.json()]


def test_a_category_in_use_cannot_be_deactivated(
    client: httpx.Client, admin: dict[str, Any], author: dict[str, Any]
) -> None:
    """A published story links `/category/<slug>`; deactivating would turn that link into a 404."""
    category = _new_category(client, admin)
    tag = _new_tag(client, admin)

    publish_story(
        client,
        author["token"],
        admin["token"],
        category_ids=[category["id"]],
        tag_ids=[tag["id"]],
    )

    rows = request(client, "GET", CATEGORIES, token=admin["token"], params={"limit": 100}).json()
    used = next(row for row in rows if row["id"] == category["id"])
    assert used["usage_count"] >= 1

    assert_error(
        request(
            client,
            "PATCH",
            f"/api/v1/categories/{category['id']}",
            token=admin["token"],
            json={"is_active": False},
        ),
        409,
        "CATEGORY_IN_USE",
    )
    tag_rows = request(client, "GET", TAGS, token=admin["token"], params={"limit": 100}).json()
    assert next(row for row in tag_rows if row["id"] == tag["id"])["usage_count"] >= 1
    assert_error(
        request(
            client,
            "PATCH",
            f"/api/v1/tags/{tag['id']}",
            token=admin["token"],
            json={"is_active": False},
        ),
        409,
        "TAG_IN_USE",
    )

    # Still active, so the story page's links keep working.
    read = request(client, "GET", f"/api/v1/categories/{category['id']}")
    assert read.status_code == 200
    assert read.json()["is_active"] is True


def test_admin_taxonomy_ordering_is_whitelisted(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    ok = request(
        client, "GET", CATEGORIES, token=admin["token"], params={"sort": "name", "order": "asc"}
    )
    assert ok.status_code == 200
    assert_error(
        request(client, "GET", CATEGORIES, token=admin["token"], params={"sort": "evil"}),
        422,
        "VALIDATION_ERROR",
    )
    assert_error(
        request(client, "GET", TAGS, token=admin["token"], params={"order": "sideways"}),
        422,
        "VALIDATION_ERROR",
    )


def _detach(client: httpx.Client, admin: dict[str, Any], kind: str, record_id: int) -> httpx.Response:
    return request(
        client, "POST", f"/api/v1/admin/{kind}/{record_id}/detach", token=admin["token"]
    )


def test_detach_clears_the_409_and_leaves_the_record_active(
    client: httpx.Client, admin: dict[str, Any], author: dict[str, Any]
) -> None:
    """The whole point of ADR-040: one call replaces "open every story and untick the box"."""
    category = _new_category(client, admin)
    tag = _new_tag(client, admin)
    published = publish_story(
        client,
        author["token"],
        admin["token"],
        category_ids=[category["id"]],
        tag_ids=[tag["id"]],
    )
    story_id = published["story"]["id"]

    # Warm the Redis detail cache: `story_response` embeds the categories, so a detach that forgets
    # to drop `stories:detail:{id}` would keep serving the old payload.
    cached_before = request(client, "GET", f"/api/v1/stories/{story_id}")
    assert cached_before.status_code == 200, cached_before.text
    assert category["id"] in [row["id"] for row in cached_before.json()["categories"]]

    # Before: both refusals.
    for kind, record_id, code in (
        ("categories", category["id"], "CATEGORY_IN_USE"),
        ("tags", tag["id"], "TAG_IN_USE"),
    ):
        assert_error(
            request(
                client,
                "PATCH",
                f"/api/v1/{kind}/{record_id}",
                token=admin["token"],
                json={"is_active": False},
            ),
            409,
            code,
        )

    detached_category = _detach(client, admin, "categories", category["id"])
    assert detached_category.status_code == 200, detached_category.text
    body = detached_category.json()
    assert body == {
        "detached_stories": 1,
        "published_stories": 1,
        "inactive_stories": 0,
    }

    detached_tag = _detach(client, admin, "tags", tag["id"])
    assert detached_tag.status_code == 200, detached_tag.text
    assert detached_tag.json()["detached_stories"] == 1

    # The story no longer carries either record, and its detail read is not served from cache.
    story = request(client, "GET", f"/api/v1/stories/{story_id}")
    assert story.status_code == 200, story.text
    assert category["id"] not in [row["id"] for row in story.json()["categories"]]
    assert tag["id"] not in [row["id"] for row in story.json()["tags"]]

    # The detach itself did not deactivate anything: retiring stays a second, explicit decision.
    still_active = request(client, "GET", f"/api/v1/categories/{category['id']}")
    assert still_active.status_code == 200
    assert still_active.json()["is_active"] is True

    # Now the 409 is gone.
    for kind, record_id in (("categories", category["id"]), ("tags", tag["id"])):
        off = request(
            client,
            "PATCH",
            f"/api/v1/{kind}/{record_id}",
            token=admin["token"],
            json={"is_active": False},
        )
        assert off.status_code == 200, off.text
        assert off.json()["is_active"] is False


def test_detach_also_clears_drafts(
    client: httpx.Client, admin: dict[str, Any], author: dict[str, Any]
) -> None:
    """A draft left behind would publish a dead `/category/<slug>` link on approval.

    `ModerationService.approve_story` does not re-validate the taxonomy, so the detach has to clear
    every live story, not just the published ones.
    """
    category = _new_category(client, admin)
    draft = create_story(client, author["token"], category_ids=[category["id"]])

    published = publish_story(
        client, author["token"], admin["token"], category_ids=[category["id"]]
    )
    assert published["story"]["id"] != draft["id"]

    response = _detach(client, admin, "categories", category["id"])
    assert response.status_code == 200, response.text
    assert response.json() == {
        "detached_stories": 2,
        "published_stories": 1,
        "inactive_stories": 1,
    }

    remaining = request(client, "GET", f"/api/v1/stories/{draft['id']}", token=author["token"])
    assert remaining.status_code == 200, remaining.text
    assert remaining.json()["categories"] == []


def test_detach_is_idempotent_and_admin_only(
    client: httpx.Client, admin: dict[str, Any], reader: dict[str, Any]
) -> None:
    category = _new_category(client, admin)

    first = _detach(client, admin, "categories", category["id"])
    assert first.status_code == 200, first.text
    assert first.json()["detached_stories"] == 0

    second = _detach(client, admin, "categories", category["id"])
    assert second.status_code == 200, second.text
    assert second.json() == {
        "detached_stories": 0,
        "published_stories": 0,
        "inactive_stories": 0,
    }

    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/admin/categories/{category['id']}/detach",
            token=reader["token"],
        ),
        403,
        "FORBIDDEN",
    )
    assert_error(
        request(client, "POST", "/api/v1/admin/categories/99999999/detach", token=admin["token"]),
        404,
        "NOT_FOUND",
    )
    assert_error(
        request(client, "POST", "/api/v1/admin/tags/99999999/detach", token=admin["token"]),
        404,
        "NOT_FOUND",
    )

