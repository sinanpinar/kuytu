"""Stories, chapters, autosave, search and pagination."""

from __future__ import annotations

from typing import Any

import httpx
from support import (
    assert_error,
    create_chapter,
    create_story,
    publish_story,
    request,
    submit_story,
    unique,
)


def test_created_story_starts_as_a_draft(client: httpx.Client, author: dict[str, Any]) -> None:
    story = create_story(client, author["token"], title=f"E2E Draft {unique()}")
    assert story["status"] == "draft"
    assert story["author_id"] == author["id"]
    assert story["published_at"] is None



# ── Taxonomy validation on write (B-83) ───────────────────────────────
# `category_ids` went through a validator from the start; `tag_ids` did not, so a retired tag was
# written silently (the foreign key still resolves) and an unknown one surfaced as an integrity
# error instead of a validation message.


def _new_tag(client: httpx.Client, admin: dict[str, Any]) -> dict[str, Any]:
    slug = unique("e2e-wtag").replace("_", "-")
    response = request(
        client,
        "POST",
        "/api/v1/tags",
        token=admin["token"],
        json={"name": f"E2E Write Tag {slug}", "slug": slug},
    )
    assert response.status_code == 201, response.text
    return response.json()


def test_an_unknown_tag_id_is_a_validation_error_not_a_crash(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/stories",
            token=author["token"],
            json={"title": unique("e2e_badtag"), "tag_ids": [99_999_999]},
        ),
        422,
        "VALIDATION_ERROR",
    )


def test_a_retired_tag_cannot_be_assigned(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    tag = _new_tag(client, admin)
    off = request(
        client,
        "PATCH",
        f"/api/v1/tags/{tag['id']}",
        token=admin["token"],
        json={"is_active": False},
    )
    assert off.status_code == 200, off.text

    assert_error(
        request(
            client,
            "POST",
            "/api/v1/stories",
            token=author["token"],
            json={"title": unique("e2e_retiredtag"), "tag_ids": [tag["id"]]},
        ),
        422,
        "VALIDATION_ERROR",
    )


def test_the_tag_cap_is_enforced_on_create_and_update(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    tags = [_new_tag(client, admin) for _ in range(11)]
    ids = [tag["id"] for tag in tags]

    assert_error(
        request(
            client,
            "POST",
            "/api/v1/stories",
            token=author["token"],
            json={"title": unique("e2e_manytags"), "tag_ids": ids},
        ),
        422,
        "VALIDATION_ERROR",
    )

    story = create_story(client, author["token"], tag_ids=ids[:10])
    assert len(story["tags"]) == 10

    assert_error(
        request(
            client,
            "PATCH",
            f"/api/v1/stories/{story['id']}",
            token=author["token"],
            json={"tag_ids": ids},
        ),
        422,
        "VALIDATION_ERROR",
    )


def test_valid_tags_are_stored_and_update_replaces_them(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    first, second = _new_tag(client, admin), _new_tag(client, admin)
    story = create_story(client, author["token"], tag_ids=[first["id"], second["id"]])
    assert {tag["id"] for tag in story["tags"]} == {first["id"], second["id"]}

    patched = request(
        client,
        "PATCH",
        f"/api/v1/stories/{story['id']}",
        token=author["token"],
        json={"tag_ids": [second["id"]]},
    )
    assert patched.status_code == 200, patched.text
    assert [tag["id"] for tag in patched.json()["tags"]] == [second["id"]]


def test_a_draft_is_only_visible_to_its_author(
    client: httpx.Client,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
    admin: dict[str, Any],
) -> None:
    story = create_story(client, author["token"])

    assert request(client, "GET", f"/api/v1/stories/{story['id']}").status_code == 404
    assert request(
        client, "GET", f"/api/v1/stories/{story['id']}", token=reader["token"]
    ).status_code == 404
    assert request(
        client, "GET", f"/api/v1/stories/{story['id']}", token=author["token"]
    ).status_code == 200
    # Staff can always inspect content that is waiting for a decision.
    assert request(
        client, "GET", f"/api/v1/stories/{story['id']}", token=moderator["token"]
    ).status_code == 200
    assert request(
        client, "GET", f"/api/v1/stories/{story['id']}", token=admin["token"]
    ).status_code == 200


def test_published_stories_are_public(
    client: httpx.Client, published: dict[str, Any]
) -> None:
    response = request(client, "GET", f"/api/v1/stories/{published['story']['id']}")
    assert response.status_code == 200
    assert response.json()["status"] == "published"

    chapter = request(
        client,
        "GET",
        f"/api/v1/stories/{published['story']['id']}/chapters/{published['chapter']['id']}",
    )
    assert chapter.status_code == 200
    assert chapter.json()["content"]


def test_author_can_update_own_draft(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    response = request(
        client,
        "PATCH",
        f"/api/v1/stories/{story['id']}",
        token=author["token"],
        json={"title": "E2E Renamed Story", "is_ai_generated": True},
    )
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["title"] == "E2E Renamed Story"
    assert body["is_ai_generated"] is True
    assert body["categories"] == []


def test_nobody_else_can_update_a_story(
    client: httpx.Client, author: dict[str, Any], reader: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    assert_error(
        request(
            client,
            "PATCH",
            f"/api/v1/stories/{story['id']}",
            token=reader["token"],
            json={"title": "Hijacked"},
        ),
        403,
        "FORBIDDEN",
    )


def test_story_update_validates_input(client: httpx.Client, author: dict[str, Any]) -> None:
    story = create_story(client, author["token"])
    for payload in (
        {"title": ""},
        {"category_ids": [1, 2, 3, 4]},
        {"cover_url": "javascript:alert(1)"},
    ):
        response = request(
            client, "PATCH", f"/api/v1/stories/{story['id']}", token=author["token"], json=payload
        )
        assert_error(response, 422, "VALIDATION_ERROR")


def test_markup_in_a_story_title_is_stripped(client: httpx.Client, author: dict[str, Any]) -> None:
    story = create_story(
        client, author["token"], title="<script>alert(1)</script>Clean title"
    )
    assert story["title"] == "Clean title"


def test_updating_a_missing_story_is_404(client: httpx.Client, author: dict[str, Any]) -> None:
    assert_error(
        request(
            client,
            "PATCH",
            "/api/v1/stories/999999999",
            token=author["token"],
            json={"title": "Ghost"},
        ),
        404,
        "NOT_FOUND",
    )


def test_submitting_requires_a_chapter_and_a_draft(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    assert_error(
        request(client, "POST", f"/api/v1/stories/{story['id']}/submit", token=author["token"]),
        422,
        "VALIDATION_ERROR",
    )

    create_chapter(client, author["token"], story["id"])
    submitted = submit_story(client, author["token"], story["id"])
    assert submitted["status"] == "pending_review"
    assert submitted["author_declaration_at"] is not None

    # A second submission is refused, and so is editing while under review.
    assert_error(
        request(client, "POST", f"/api/v1/stories/{story['id']}/submit", token=author["token"]),
        422,
        "VALIDATION_ERROR",
    )
    assert_error(
        request(
            client,
            "PATCH",
            f"/api/v1/stories/{story['id']}",
            token=author["token"],
            json={"title": "Change while in review"},
        ),
        422,
        "VALIDATION_ERROR",
    )


def test_chapters_count_words_and_get_sequential_order(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    first = create_chapter(client, author["token"], story["id"], content="one two three")
    second = create_chapter(client, author["token"], story["id"], content="four five")

    assert first["word_count"] == 3
    assert second["ordering"] > first["ordering"]

    detail = request(client, "GET", f"/api/v1/stories/{story['id']}", token=author["token"])
    assert detail.json()["word_count"] == 5


def test_author_updates_and_deletes_a_chapter(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"])

    updated = request(
        client,
        "PATCH",
        f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}",
        token=author["token"],
        json={"title": "E2E Chapter Renamed", "content": "a b c d"},
    )
    assert updated.status_code == 200, updated.text
    assert updated.json()["word_count"] == 4

    deleted = request(
        client,
        "DELETE",
        f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}",
        token=author["token"],
    )
    assert deleted.status_code == 200
    assert request(
        client,
        "GET",
        f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}",
        token=author["token"],
    ).status_code == 404


def test_chapters_are_owner_only_to_write(
    client: httpx.Client, author: dict[str, Any], reader: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"])

    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/stories/{story['id']}/chapters",
            token=reader["token"],
            json={"title": "Intruder", "content": "nope"},
        ),
        403,
        "FORBIDDEN",
    )
    assert_error(
        request(
            client,
            "PATCH",
            f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}",
            token=reader["token"],
            json={"title": "Intruder"},
        ),
        403,
        "FORBIDDEN",
    )
    assert_error(
        request(
            client,
            "DELETE",
            f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}",
            token=reader["token"],
        ),
        403,
        "FORBIDDEN",
    )


def test_draft_chapters_are_hidden_from_readers(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"])

    assert request(
        client, "GET", f"/api/v1/stories/{story['id']}/chapters"
    ).status_code == 404
    assert request(
        client, "GET", f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}"
    ).status_code == 404
    assert request(
        client, "GET", f"/api/v1/stories/{story['id']}/chapters", token=author["token"]
    ).status_code == 200


def test_chapter_must_belong_to_the_story(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    first = create_story(client, author["token"])
    second = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], first["id"])

    response = request(
        client, "GET", f"/api/v1/stories/{second['id']}/chapters/{chapter['id']}"
    )
    assert_error(response, 404, "NOT_FOUND")


def test_autosave_is_versioned_and_owner_only(
    client: httpx.Client, author: dict[str, Any], reader: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"])
    path = f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}/autosave"

    assert_error(request(client, "GET", path, token=author["token"]), 404, "NOT_FOUND")

    first = request(client, "POST", path, token=author["token"], json={"content": "draft one"})
    assert first.status_code == 200, first.text
    assert first.json()["version"] == 1

    second = request(client, "POST", path, token=author["token"], json={"content": "draft two"})
    assert second.json()["version"] == 2

    stored = request(client, "GET", path, token=author["token"])
    assert stored.status_code == 200
    assert stored.json()["content"] == "draft two"

    assert_error(request(client, "GET", path, token=reader["token"]), 403, "FORBIDDEN")
    assert_error(
        request(client, "POST", path, token=reader["token"], json={"content": "hijack"}),
        403,
        "FORBIDDEN",
    )
    assert_error(request(client, "POST", path, json={"content": "anon"}), 401, "UNAUTHORIZED")


def test_deleting_a_story_cascades_to_its_chapters(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any], reader: dict[str, Any]
) -> None:
    published = publish_story(client, author["token"], admin["token"])
    story_id = published["story"]["id"]
    chapter_id = published["chapter"]["id"]

    assert_error(
        request(client, "DELETE", f"/api/v1/stories/{story_id}", token=reader["token"]),
        403,
        "FORBIDDEN",
    )

    # A published story must be unpublished first; a direct delete is refused.
    assert_error(
        request(client, "DELETE", f"/api/v1/stories/{story_id}", token=author["token"]),
        422,
        "VALIDATION_ERROR",
    )
    assert (
        request(
            client, "POST", f"/api/v1/stories/{story_id}/unpublish", token=author["token"]
        ).status_code
        == 200
    )
    assert request(
        client, "DELETE", f"/api/v1/stories/{story_id}", token=author["token"]
    ).status_code == 200

    assert_error(request(client, "GET", f"/api/v1/stories/{story_id}"), 404, "NOT_FOUND")
    assert_error(
        request(client, "GET", f"/api/v1/stories/{story_id}/chapters/{chapter_id}"),
        404,
        "NOT_FOUND",
    )
    assert_error(
        request(
            client,
            "GET",
            f"/api/v1/stories/{story_id}/chapters/{chapter_id}",
            token=author["token"],
        ),
        404,
        "NOT_FOUND",
    )


def test_author_lists_own_stories_including_drafts(
    client: httpx.Client, author: dict[str, Any], reader: dict[str, Any], admin: dict[str, Any]
) -> None:
    draft = create_story(client, author["token"])
    published = publish_story(client, author["token"], admin["token"])

    response = request(client, "GET", "/api/v1/users/me/stories", token=author["token"])
    assert response.status_code == 200, response.text
    ids = {item["id"] for item in response.json()}
    assert {draft["id"], published["story"]["id"]} <= ids

    # Somebody else's drafts never appear in my list.
    assert draft["id"] not in {item["id"] for item in
        request(client, "GET", "/api/v1/users/me/stories", token=reader["token"]).json()}
    assert_error(request(client, "GET", "/api/v1/users/me/stories"), 401, "UNAUTHORIZED")


def test_published_listing_hides_drafts(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    draft = create_story(client, author["token"])
    listing = request(client, "GET", "/api/v1/stories", params={"limit": 100})
    assert listing.status_code == 200
    assert draft["id"] not in {item["id"] for item in listing.json()}
    assert all(item["status"] == "published" for item in listing.json())


def test_published_listing_carries_the_ai_flag(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """Cards need `is_ai_generated` from the list itself; a detail call per card is not an option."""
    human = publish_story(
        client, author["token"], admin["token"], title=unique("e2e_human_story")
    )
    # A generation job creates the story already marked, exactly like this.
    machine = publish_story(
        client,
        author["token"],
        admin["token"],
        title=unique("e2e_ai_story"),
        is_ai_generated=True,
    )

    listing = request(client, "GET", "/api/v1/stories", params={"limit": 100}).json()
    by_id = {item["id"]: item for item in listing}
    assert by_id[human["story"]["id"]]["is_ai_generated"] is False
    assert by_id[machine["story"]["id"]]["is_ai_generated"] is True


def test_listing_filters_by_category_with_and_semantics(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    categories = request(client, "GET", "/api/v1/categories", params={"limit": 3}).json()
    assert len(categories) >= 2, "the seeded taxonomy must provide at least two categories"
    first, second = categories[0]["id"], categories[1]["id"]

    both = publish_story(
        client, author["token"], admin["token"], category_ids=[first, second]
    )["story"]
    only_first = publish_story(
        client, author["token"], admin["token"], category_ids=[first]
    )["story"]
    only_second = publish_story(
        client, author["token"], admin["token"], category_ids=[second]
    )["story"]

    # A story answers with the categories it carries (the junction table is the source).
    assert {category["id"] for category in both["categories"]} == {first, second}

    by_first = request(
        client, "GET", "/api/v1/stories", params={"category": first, "limit": 100}
    )
    assert by_first.status_code == 200, by_first.text
    first_ids = {item["id"] for item in by_first.json()}
    assert {both["id"], only_first["id"]} <= first_ids
    assert only_second["id"] not in first_ids

    # Two categories mean AND: repeat the parameter or use the compact comma form.
    for params in (
        {"category": [first, second], "limit": 100},
        {"categories": f"{first},{second}", "limit": 100},
    ):
        filtered = request(client, "GET", "/api/v1/stories", params=params)
        assert filtered.status_code == 200, filtered.text
        ids = {item["id"] for item in filtered.json()}
        assert both["id"] in ids
        assert only_first["id"] not in ids
        assert only_second["id"] not in ids

    for sort in ("newest", "oldest", "popular"):
        assert request(client, "GET", "/api/v1/stories", params={"sort": sort}).status_code == 200


def test_pagination_bounds_are_enforced(client: httpx.Client) -> None:
    assert_error(
        request(client, "GET", "/api/v1/stories", params={"limit": 101}), 422, "VALIDATION_ERROR"
    )
    assert_error(
        request(client, "GET", "/api/v1/stories", params={"skip": -1}), 422, "VALIDATION_ERROR"
    )
    page = request(client, "GET", "/api/v1/stories", params={"limit": 1})
    assert page.status_code == 200
    assert len(page.json()) <= 1


def test_fulltext_search_finds_published_stories(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    marker = unique("e2equasar")
    published = publish_story(
        client, author["token"], admin["token"], title=f"{marker} title"
    )

    found = request(client, "GET", "/api/v1/search/stories", params={"q": marker})
    assert found.status_code == 200, found.text
    assert published["story"]["id"] in {item["id"] for item in found.json()}

    missing = request(client, "GET", "/api/v1/search/stories", params={"q": f"{marker}zzz"})
    assert missing.status_code == 200
    assert missing.json() == []

    # Drafts are not searchable.
    draft = create_story(client, author["token"], title=f"{marker} draft")
    assert draft["id"] not in {
        item["id"]
        for item in request(client, "GET", "/api/v1/search/stories", params={"q": marker}).json()
    }


def test_search_box_matches_title_description_category_and_tag(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    categories = request(client, "GET", "/api/v1/categories", params={"limit": 100}).json()
    category_ids = {category["slug"]: category["id"] for category in categories}
    tags = request(client, "GET", "/api/v1/tags", params={"limit": 100}).json()
    tag = tags[0]
    marker = unique("zephyr")

    story = publish_story(
        client,
        author["token"],
        admin["token"],
        title="The lantern in the attic",
        description=f"A quiet village, an old map and a {marker} secret.",
        category_ids=[category_ids["fantasy"]],
        tag_ids=[tag["id"]],
    )["story"]
    story_id = story["id"]

    def hits(query: str) -> set[int]:
        response = request(
            client, "GET", "/api/v1/stories", params={"q": query, "limit": 100}
        )
        assert response.status_code == 200, response.text
        return {item["id"] for item in response.json()}

    # Every field on its own: title, description, category name and tag slug.
    assert story_id in hits("lantern")
    assert story_id in hits(marker)
    assert story_id in hits("fantasy")
    assert story_id in hits(tag["slug"])

    # Words are ANDed across fields: both present → match, one missing → excluded.
    assert story_id in hits(f"lantern {marker}")
    assert story_id in hits("fantasy lantern")
    assert story_id not in hits(f"lantern notaword{marker}")

    # LIKE wildcards typed by a reader are escaped, not treated as patterns.
    escaped = request(client, "GET", "/api/v1/stories", params={"q": "a_%", "limit": 100})
    assert escaped.status_code == 200
    assert story_id not in {item["id"] for item in escaped.json()}

    # The total travels in the header and matches the unpaged result set.
    paged = request(client, "GET", "/api/v1/stories", params={"q": "fantasy lantern", "limit": 100})
    assert int(paged.headers["x-total-count"]) == len(paged.json())
    assert int(paged.headers["x-total-count"]) >= 1


def test_search_requires_a_query(client: httpx.Client) -> None:
    assert_error(request(client, "GET", "/api/v1/search/stories", params={"q": ""}), 422)


def test_author_can_withdraw_and_resubmit_a_pending_story(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])

    assert_error(
        request(client, "DELETE", f"/api/v1/stories/{story['id']}", token=author["token"]),
        422,
        "VALIDATION_ERROR",
    )

    withdrawn = request(
        client, "POST", f"/api/v1/stories/{story['id']}/withdraw", token=author["token"]
    )
    assert withdrawn.status_code == 200, withdrawn.text
    assert withdrawn.json()["status"] == "draft"

    chapters = request(
        client, "GET", f"/api/v1/stories/{story['id']}/chapters", token=author["token"]
    )
    assert chapters.json()[0]["status"] == "draft"
    assert_error(
        request(
            client, "POST", f"/api/v1/stories/{story['id']}/withdraw", token=author["token"]
        ),
        422,
        "VALIDATION_ERROR",
    )

    assert (
        request(
            client, "POST", f"/api/v1/stories/{story['id']}/submit", token=author["token"]
        ).status_code
        == 200
    )
    assert_error(
        request(
            client, "POST", f"/api/v1/stories/{story['id']}/unpublish", token=author["token"]
        ),
        422,
        "VALIDATION_ERROR",
    )


def test_author_can_unpublish_and_then_delete_a_chapter(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    published = publish_story(client, author["token"], admin["token"])
    story_id = published["story"]["id"]
    chapter_id = published["chapter"]["id"]

    unpublish = request(
        client, "POST", f"/api/v1/stories/{story_id}/unpublish", token=author["token"]
    )
    assert unpublish.status_code == 200, unpublish.text
    assert unpublish.json()["status"] == "unpublished"

    chapters = request(
        client, "GET", f"/api/v1/stories/{story_id}/chapters", token=author["token"]
    )
    assert chapters.json()[0]["status"] == "unpublished"

    deleted = request(
        client,
        "DELETE",
        f"/api/v1/stories/{story_id}/chapters/{chapter_id}",
        token=author["token"],
    )
    assert deleted.status_code == 200, deleted.text


def test_author_can_edit_and_republish_an_unpublished_story(
    client: httpx.Client,
    author: dict[str, Any],
    admin: dict[str, Any],
    reader: dict[str, Any],
) -> None:
    published = publish_story(client, author["token"], admin["token"])
    story_id = published["story"]["id"]
    chapter_id = published["chapter"]["id"]

    hidden = request(
        client, "POST", f"/api/v1/stories/{story_id}/unpublish", token=author["token"]
    )
    assert hidden.status_code == 200, hidden.text
    assert hidden.json()["status"] == "unpublished"
    reader_view = request(
        client, "GET", f"/api/v1/stories/{story_id}", token=reader["token"]
    )
    assert reader_view.status_code == 404

    # An unpublished story is editable again; the author can fix it before republishing.
    renamed = f"{published['story']['title']} revised"
    edited = request(
        client,
        "PATCH",
        f"/api/v1/stories/{story_id}",
        token=author["token"],
        json={"title": renamed},
    )
    assert edited.status_code == 200, edited.text
    assert edited.json()["title"] == renamed
    assert edited.json()["status"] == "unpublished"

    # Chapter and story both go back through review; a new revision is the republish action.
    chapter_submit = request(
        client,
        "POST",
        f"/api/v1/stories/{story_id}/chapters/{chapter_id}/submit",
        token=author["token"],
    )
    assert chapter_submit.status_code == 200, chapter_submit.text
    assert chapter_submit.json()["status"] == "pending_review"

    story_submit = request(
        client, "POST", f"/api/v1/stories/{story_id}/submit", token=author["token"]
    )
    assert story_submit.status_code == 200, story_submit.text
    assert story_submit.json()["status"] == "pending_review"

    approved = request(
        client,
        "POST",
        f"/api/v1/moderation/queue/{story_id}/approve",
        token=admin["token"],
    )
    assert approved.status_code == 200, approved.text
    assert approved.json()["status"] == "published"
    reader_view = request(
        client, "GET", f"/api/v1/stories/{story_id}", token=reader["token"]
    )
    assert reader_view.status_code == 200

    chapters = request(
        client, "GET", f"/api/v1/stories/{story_id}/chapters", token=author["token"]
    )
    assert chapters.json()[0]["status"] == "published"


def test_categories_and_tags_are_public(client: httpx.Client) -> None:
    assert request(client, "GET", "/api/v1/categories").status_code == 200
    assert request(client, "GET", "/api/v1/tags").status_code == 200
    assert_error(request(client, "GET", "/api/v1/categories/999999999"), 404, "NOT_FOUND")
    assert_error(request(client, "GET", "/api/v1/tags/999999999"), 404, "NOT_FOUND")



def test_story_accepts_at_most_three_categories(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    categories = request(client, "GET", "/api/v1/categories", params={"limit": 4}).json()
    assert len(categories) >= 4, "the seeded taxonomy must provide four categories"
    ids = [category["id"] for category in categories[:4]]

    too_many = request(
        client,
        "POST",
        "/api/v1/stories",
        token=author["token"],
        json={"title": unique("categories"), "category_ids": ids},
    )
    assert_error(too_many, 422, "VALIDATION_ERROR")

    created = create_story(client, author["token"], category_ids=ids[:3])
    assert {category["id"] for category in created["categories"]} == set(ids[:3])

    # An edit replaces the whole set, so clearing it removes every junction row.
    cleared = request(
        client,
        "PATCH",
        f"/api/v1/stories/{created['id']}",
        token=author["token"],
        json={"category_ids": [ids[3]]},
    )
    assert cleared.status_code == 200, cleared.text
    assert [category["id"] for category in cleared.json()["categories"]] == [ids[3]]

    emptied = request(
        client,
        "PATCH",
        f"/api/v1/stories/{created['id']}",
        token=author["token"],
        json={"category_ids": []},
    )
    assert emptied.status_code == 200, emptied.text
    assert emptied.json()["categories"] == []


def test_author_story_shelf_lists_only_published_stories(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    draft = create_story(client, author["token"])
    published = publish_story(client, author["token"], admin["token"])["story"]

    shelf = request(client, "GET", f"/api/v1/users/{author['id']}/stories", params={"limit": 100})
    assert shelf.status_code == 200, shelf.text
    ids = {item["id"] for item in shelf.json()}
    assert published["id"] in ids
    assert draft["id"] not in ids
    assert all(item["status"] == "published" for item in shelf.json())

    unknown = request(client, "GET", "/api/v1/users/999999/stories")
    assert unknown.status_code == 200
    assert unknown.json() == []



# ── The chapter list counts, and a draft stops stealing a reader's slot (ADR-119) ───────────
#
# `GET /stories/{id}/chapters` sent no `X-Total-Count`, so the reader's proxy could only *guess*
# whether an absent reading order was missing or merely on a later page: it asked for one page and
# treated a full page as "unknown" (`lib/content/exists.ts`). Worse, `LIMIT/OFFSET` ran over every
# live chapter while the reader's filter ran in memory afterwards, so a draft chapter consumed a
# slot of the reader's page — the page came back short and the boundary moved.


def _published_story_with(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any], chapters: int
) -> int:
    """One published story carrying `chapters` published chapters, via the moderator flow."""
    story = create_story(client, author["token"])
    for _ in range(chapters):
        create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])
    approved = request(
        client,
        "POST",
        f"/api/v1/moderation/queue/{story['id']}/approve",
        token=admin["token"],
    )
    assert approved.status_code == 200, approved.text
    return int(story["id"])


def _chapter_page(client: httpx.Client, story_id: int, **params: Any) -> httpx.Response:
    return request(client, "GET", f"/api/v1/stories/{story_id}/chapters", params=params)


def _publish_one_chapter(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any], story_id: int, chapter_id: int
) -> None:
    """Submit and approve a single chapter of an already published story."""
    submitted = request(
        client,
        "POST",
        f"/api/v1/stories/{story_id}/chapters/{chapter_id}/submit",
        token=author["token"],
    )
    assert submitted.status_code == 200, submitted.text
    approved = request(
        client,
        "POST",
        f"/api/v1/moderation/chapters/{chapter_id}/approve",
        token=admin["token"],
    )
    assert approved.status_code == 200, approved.text


def test_the_chapter_list_counts_what_the_reader_can_see(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """The header counts the reader's list, not the author's: five live chapters, three visible."""
    story_id = _published_story_with(client, author, admin, 3)
    # Added after approval, so they stay `draft`: the author sees them, a reader must not.
    create_chapter(client, author["token"], story_id)
    create_chapter(client, author["token"], story_id)

    reader = _chapter_page(client, story_id)
    assert reader.status_code == 200, reader.text
    assert int(reader.headers["x-total-count"]) == 3
    assert len(reader.json()) == 3

    owner = request(
        client, "GET", f"/api/v1/stories/{story_id}/chapters", token=author["token"]
    )
    assert owner.status_code == 200, owner.text
    assert int(owner.headers["x-total-count"]) == 5
    assert len(owner.json()) == 5



def test_a_draft_chapter_does_not_consume_a_readers_page_slot(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """Two pages of two must be disjoint and full; a draft in between used to shorten page one.

    The story ends up published → draft → published → draft → published, so a `LIMIT 2` taken
    before the visibility filter hands page one a single visible row and page two a repeat.
    """
    story_id = _published_story_with(client, author, admin, 1)
    create_chapter(client, author["token"], story_id)  # draft
    second = create_chapter(client, author["token"], story_id)
    _publish_one_chapter(client, author, admin, story_id, second["id"])
    create_chapter(client, author["token"], story_id)  # draft
    third = create_chapter(client, author["token"], story_id)
    _publish_one_chapter(client, author, admin, story_id, third["id"])

    first_page = _chapter_page(client, story_id, limit=2, skip=0)
    second_page = _chapter_page(client, story_id, limit=2, skip=2)
    assert first_page.status_code == 200 and second_page.status_code == 200, (
        first_page.text,
        second_page.text,
    )
    assert int(first_page.headers["x-total-count"]) == 3
    assert int(second_page.headers["x-total-count"]) == 3
    assert len(first_page.json()) == 2
    assert len(second_page.json()) == 1
    first_ids = {item["id"] for item in first_page.json()}
    second_ids = {item["id"] for item in second_page.json()}
    assert not first_ids & second_ids, "a page repeated a row"


def test_the_chapter_total_matches_a_single_page(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """A short list says so exactly: the number and the rows cannot disagree."""
    story_id = _published_story_with(client, author, admin, 2)

    page = _chapter_page(client, story_id)
    assert page.status_code == 200, page.text
    assert int(page.headers["x-total-count"]) == len(page.json()) == 2


def test_a_locked_chapter_is_still_counted(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """A paywalled chapter is part of the table of contents — its body is what is withheld."""
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    create_chapter(client, author["token"], story["id"], is_free=False, price_coins=25)
    submit_story(client, author["token"], story["id"])
    approved = request(
        client,
        "POST",
        f"/api/v1/moderation/queue/{story['id']}/approve",
        token=admin["token"],
    )
    assert approved.status_code == 200, approved.text

    page = _chapter_page(client, story["id"])
    assert page.status_code == 200, page.text
    assert int(page.headers["x-total-count"]) == 2
    rows = page.json()
    assert len(rows) == 2
    # The paywall withholds the body and keeps the metadata (ADR-095): two rows, one of them empty.
    withheld = [row for row in rows if row["content"] is None]
    assert len(withheld) == 1, rows
    assert withheld[0]["price_coins"] == 25
    assert withheld[0]["is_free"] is False

