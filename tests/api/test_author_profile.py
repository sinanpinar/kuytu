"""The public author page's data: shelf total and order, follow pair, list totals (ADR-137).

The author page shows "N stories" and the followers/following counters, and lets a reader sort the
shelf by the same orders as the catalogue. Three additive pieces of the API make that possible:

* `GET /users/{id}/stories?sort=` answers `X-Total-Count` and honours the shared order whitelist;
* `GET /users/{id}/followers` and `/following` answer `X-Total-Count`;
* `GET /users/{id}/social` carries `following_count` beside `follower_count`.

Like the catalogue specs, the shelf order is pinned by setting `view_count` directly: the view
counter is covered by `test_story_counters.py`, here we only assert what `sort` selects.
"""

from __future__ import annotations

from typing import Any

import httpx
from sqlalchemy import text
from support import publish_story, register, request, unique


def test_the_author_shelf_reports_a_total_and_sorts_by_the_shared_whitelist(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any], db: Any
) -> None:
    fresh = register(client, prefix="e2e_shelf_author")
    older = publish_story(client, fresh["token"], admin["token"], title=unique("shelf first"))
    newer = publish_story(client, fresh["token"], admin["token"], title=unique("shelf second"))

    shelf = request(client, "GET", f"/api/v1/users/{fresh['id']}/stories")
    assert shelf.status_code == 200, shelf.text
    assert shelf.headers.get("x-total-count") == "2"
    assert [item["id"] for item in shelf.json()] == [
        newer["story"]["id"],
        older["story"]["id"],
    ]

    # The readership order: the older story carries the larger counter and comes first.
    db.execute(
        text("UPDATE stories SET view_count = 1600000000 WHERE id = :id"),
        {"id": older["story"]["id"]},
    )
    db.execute(
        text("UPDATE stories SET view_count = 1500000000 WHERE id = :id"),
        {"id": newer["story"]["id"]},
    )
    db.commit()

    by_reads = request(
        client,
        "GET",
        f"/api/v1/users/{fresh['id']}/stories",
        params={"sort": "most_read", "limit": 20},
    )
    assert by_reads.status_code == 200, by_reads.text
    assert [item["id"] for item in by_reads.json()] == [
        older["story"]["id"],
        newer["story"]["id"],
    ]
    assert by_reads.headers.get("x-total-count") == "2"

    # An unknown order falls back to newest rather than failing or interpolating.
    unknown = request(
        client, "GET", f"/api/v1/users/{fresh['id']}/stories", params={"sort": "inject me"}
    )
    assert unknown.status_code == 200
    assert [item["id"] for item in unknown.json()] == [
        newer["story"]["id"],
        older["story"]["id"],
    ]


def test_the_follow_lists_report_totals_and_the_profile_reports_both_counters(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    person = register(client, prefix="e2e_follow_pair")
    follower = register(client, prefix="e2e_follow_pair_fan")
    followed = register(client, prefix="e2e_follow_pair_target")

    # `person` follows `followed`; `follower` follows `person`.
    for actor, target in ((person, followed), (follower, person)):
        toggled = request(
            client, "POST", f"/api/v1/users/{target['id']}/follow", token=actor["token"]
        )
        assert toggled.status_code == 200, toggled.text

    state = request(client, "GET", f"/api/v1/users/{person['id']}/social")
    assert state.status_code == 200, state.text
    body = state.json()
    assert body["follower_count"] == 1
    assert body["following_count"] == 1

    followers = request(client, "GET", f"/api/v1/users/{person['id']}/followers")
    assert followers.status_code == 200, followers.text
    assert followers.headers.get("x-total-count") == "1"
    assert [row["id"] for row in followers.json()] == [follower["id"]]

    following = request(client, "GET", f"/api/v1/users/{person['id']}/following")
    assert following.status_code == 200, following.text
    assert following.headers.get("x-total-count") == "1"
    assert [row["id"] for row in following.json()] == [followed["id"]]

    # Nobody follows `follower` and `followed` follows nobody: zero, and still a header (a pager
    # needs the number).
    empty = request(client, "GET", f"/api/v1/users/{follower['id']}/followers")
    assert empty.status_code == 200
    assert empty.headers.get("x-total-count") == "0"
    assert empty.json() == []

    no_following = request(client, "GET", f"/api/v1/users/{followed['id']}/following")
    assert no_following.status_code == 200
    assert no_following.headers.get("x-total-count") == "0"
    assert no_following.json() == []
