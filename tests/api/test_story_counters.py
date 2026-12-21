"""Story counters and the readership orders (ADR-136).

`view_count`, `like_count` and `favorite_count` are additive fields on the story card and detail;
`most_read` and `most_liked` are the two new sort values. The rules pinned here:

* a read counts once the chapter is **readable** — visibility and the paywall already passed;
* one visitor counts once per story per day (the Redis dedupe gate);
* the author's own read and a staff preview are not readership;
* likes and favourites are counted from the relation tables, so the card can never disagree with
  the social endpoint after a toggle.
"""

from __future__ import annotations

from typing import Any

import httpx
from sqlalchemy import text
from support import publish_story, register, request, unique


def _read(
    client: httpx.Client,
    story_id: int,
    chapter_id: int,
    *,
    user_agent: str,
    token: str | None = None,
) -> httpx.Response:
    """Open one chapter the way a browser does: with a distinguishing user agent."""
    return request(
        client,
        "GET",
        f"/api/v1/stories/{story_id}/chapters/{chapter_id}",
        token=token,
        headers={"User-Agent": user_agent},
    )


def _detail(client: httpx.Client, story_id: int) -> dict[str, Any]:
    response = request(client, "GET", f"/api/v1/stories/{story_id}")
    assert response.status_code == 200, response.text
    return response.json()


def _view_count(db: Any, story_id: int) -> int:
    """The stored counter, read directly.

    `GET /stories/{id}` is served from the story cache for up to 60 s, and the view counter is
    deliberately not flushed into it on every read (ADR-136) — a spec that asserted through the
    cached payload would be measuring the cache, not the counter. `commit()` starts a fresh
    snapshot: the session's default REPEATABLE READ would otherwise keep reading the old one.
    """
    db.commit()
    row = db.execute(
        text("SELECT view_count FROM stories WHERE id = :id"), {"id": story_id}
    ).first()
    assert row is not None
    return int(row[0])


def test_the_card_and_the_detail_carry_the_counters(
    client: httpx.Client,
    author: dict[str, Any],
    admin: dict[str, Any],
    reader: dict[str, Any],
) -> None:
    marker = unique("e2ecount")
    published = publish_story(client, author["token"], admin["token"], title=f"{marker} card")
    story_id = published["story"]["id"]

    liked = request(client, "POST", f"/api/v1/stories/{story_id}/like", token=reader["token"])
    assert liked.status_code == 200, liked.text
    favorited = request(
        client, "POST", f"/api/v1/stories/{story_id}/favorite", token=reader["token"]
    )
    assert favorited.status_code == 200, favorited.text

    # The list query uses the fresh marker, so it is a new cache key and cannot be a stale page.
    listed = request(client, "GET", "/api/v1/stories", params={"q": marker, "limit": 100})
    assert listed.status_code == 200, listed.text
    cards = [card for card in listed.json() if card["id"] == story_id]
    assert len(cards) == 1, listed.text
    assert cards[0]["like_count"] == 1
    assert cards[0]["favorite_count"] == 1
    assert cards[0]["view_count"] == 0

    detail = _detail(client, story_id)
    assert detail["like_count"] == 1
    assert detail["favorite_count"] == 1
    assert detail["view_count"] == 0

    # Unliking is reflected on the very next read — the counter is derived, not cached.
    unliked = request(client, "POST", f"/api/v1/stories/{story_id}/like", token=reader["token"])
    assert unliked.status_code == 200
    assert _detail(client, story_id)["like_count"] == 0


def test_a_read_counts_once_per_visitor_and_never_for_the_author_or_staff(
    client: httpx.Client,
    author: dict[str, Any],
    admin: dict[str, Any],
    moderator: dict[str, Any],
    db: Any,
    redis_client: Any,
) -> None:
    published = publish_story(client, author["token"], admin["token"])
    story_id = published["story"]["id"]
    chapter_id = published["chapter"]["id"]
    visitor = unique("e2eviewer")

    first = _read(client, story_id, chapter_id, user_agent=visitor)
    assert first.status_code == 200, first.text
    assert _view_count(db, story_id) == 1

    # The same visitor (same client + user agent) reads again: the dedupe gate absorbs it.
    again = _read(client, story_id, chapter_id, user_agent=visitor)
    assert again.status_code == 200
    assert _view_count(db, story_id) == 1

    # A different browser is a different visitor.
    other = _read(client, story_id, chapter_id, user_agent=f"{visitor}-other")
    assert other.status_code == 200
    assert _view_count(db, story_id) == 2

    # The author opening their own chapter is not readership.
    own = _read(
        client,
        story_id,
        chapter_id,
        user_agent=unique("e2eauthorview"),
        token=author["token"],
    )
    assert own.status_code == 200, own.text
    assert _view_count(db, story_id) == 2

    # Neither is a moderator previewing the story.
    preview = _read(
        client, story_id, chapter_id, user_agent=unique("e2emodview"), token=moderator["token"]
    )
    assert preview.status_code == 200, preview.text
    assert _view_count(db, story_id) == 2

    # The detail payload carries the same counter once the detail cache entry is gone.
    redis_client.delete(f"stories:detail:{story_id}")
    assert _detail(client, story_id)["view_count"] == 2


def test_most_read_orders_by_the_view_counter(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any], db: Any
) -> None:
    marker = unique("e2erankread")
    first = publish_story(client, author["token"], admin["token"], title=f"{marker} alpha")
    second = publish_story(client, author["token"], admin["token"], title=f"{marker} beta")

    # Views are counted at most once per visitor per day, so the counter is set directly: this
    # spec pins the ORDER BY, not the counting (the previous spec covers that).
    db.execute(
        text("UPDATE stories SET view_count = 1500000000 WHERE id = :id"),
        {"id": first["story"]["id"]},
    )
    db.execute(
        text("UPDATE stories SET view_count = 1400000000 WHERE id = :id"),
        {"id": second["story"]["id"]},
    )
    db.commit()

    ranked = request(
        client,
        "GET",
        "/api/v1/stories",
        params={"q": marker, "sort": "most_read", "limit": 100},
    )
    assert ranked.status_code == 200, ranked.text
    ids = [item["id"] for item in ranked.json()]
    assert ids == [first["story"]["id"], second["story"]["id"]]

    # The default order keeps newest first: the second story was created last.
    default = request(client, "GET", "/api/v1/stories", params={"q": marker, "limit": 100})
    assert [item["id"] for item in default.json()] == [
        second["story"]["id"],
        first["story"]["id"],
    ]


def test_most_liked_orders_by_the_derived_like_count(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    marker = unique("e2eranklike")
    liked_twice = publish_story(client, author["token"], admin["token"], title=f"{marker} alpha")
    liked_once = publish_story(client, author["token"], admin["token"], title=f"{marker} beta")

    first_reader = register(client, prefix="e2e_liker")
    second_reader = register(client, prefix="e2e_liker")

    for voter in (first_reader, second_reader):
        response = request(
            client,
            "POST",
            f"/api/v1/stories/{liked_twice['story']['id']}/like",
            token=voter["token"],
        )
        assert response.status_code == 200, response.text
    one = request(
        client,
        "POST",
        f"/api/v1/stories/{liked_once['story']['id']}/like",
        token=first_reader["token"],
    )
    assert one.status_code == 200, one.text

    ranked = request(
        client,
        "GET",
        "/api/v1/stories",
        params={"q": marker, "sort": "most_liked", "limit": 100},
    )
    assert ranked.status_code == 200, ranked.text
    items = ranked.json()
    assert [item["id"] for item in items] == [
        liked_twice["story"]["id"],
        liked_once["story"]["id"],
    ]
    assert [item["like_count"] for item in items] == [2, 1]

