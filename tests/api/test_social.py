"""Likes, favourites, follows, comments, notifications, blocklist and reading progress."""

from __future__ import annotations

from typing import Any

import httpx
from support import (
    assert_error,
    create_chapter,
    create_story,
    publish_story,
    register,
    request,
)


def test_like_toggles_and_counts(
    client: httpx.Client, published: dict[str, Any], reader: dict[str, Any]
) -> None:
    story_id = published["story"]["id"]

    liked = request(client, "POST", f"/api/v1/stories/{story_id}/like", token=reader["token"])
    assert liked.status_code == 200, liked.text
    assert liked.json()["liked"] is True
    assert liked.json()["like_count"] >= 1

    unliked = request(client, "POST", f"/api/v1/stories/{story_id}/like", token=reader["token"])
    assert unliked.json()["liked"] is False


def test_social_actions_require_a_session(client: httpx.Client, published: dict[str, Any]) -> None:
    story_id = published["story"]["id"]
    for path in (f"/api/v1/stories/{story_id}/like", f"/api/v1/stories/{story_id}/favorite"):
        assert_error(request(client, "POST", path), 401, "UNAUTHORIZED")


def test_social_actions_on_a_missing_story_are_404(
    client: httpx.Client, reader: dict[str, Any]
) -> None:
    for suffix in ("like", "favorite"):
        assert_error(
            request(client, "POST", f"/api/v1/stories/999999999/{suffix}", token=reader["token"]),
            404,
            "NOT_FOUND",
        )


def test_social_actions_on_a_draft_are_404(
    client: httpx.Client, author: dict[str, Any], reader: dict[str, Any]
) -> None:
    draft = create_story(client, author["token"])
    assert_error(
        request(client, "POST", f"/api/v1/stories/{draft['id']}/like", token=reader["token"]),
        404,
        "NOT_FOUND",
    )


def test_favourites_are_personal(
    client: httpx.Client, published: dict[str, Any], reader: dict[str, Any], author: dict[str, Any]
) -> None:
    story_id = published["story"]["id"]
    toggled = request(
        client, "POST", f"/api/v1/stories/{story_id}/favorite", token=reader["token"]
    )
    assert toggled.status_code == 200, toggled.text
    assert toggled.json()["favorited"] is True

    own = request(client, "GET", f"/api/v1/users/{reader['id']}/favorites", token=reader["token"])
    assert own.status_code == 200
    assert story_id in own.json()

    assert_error(
        request(client, "GET", f"/api/v1/users/{reader['id']}/favorites", token=author["token"]),
        403,
        "FORBIDDEN",
    )
    assert_error(
        request(client, "GET", f"/api/v1/users/{reader['id']}/favorites"), 401, "UNAUTHORIZED"
    )


def test_story_social_state_is_public_and_personal(
    client: httpx.Client,
    published: dict[str, Any],
    author: dict[str, Any],
) -> None:
    """G-13: the read endpoint carries the viewer flags plus the public counters.

    A fresh account keeps the test independent of what another case toggled for the shared
    fixtures: the flags start neutral and follow the toggles.
    """
    story_id = published["story"]["id"]
    path = f"/api/v1/stories/{story_id}/social"
    reader = register(client, prefix="e2e_state_reader")

    # Anonymous: counters are visible, every personal flag is false.
    anonymous = request(client, "GET", path)
    assert anonymous.status_code == 200, anonymous.text
    body = anonymous.json()
    assert body["liked"] is False
    assert body["favorited"] is False
    assert body["followed"] is False
    baseline_likes = body["like_count"]

    # A brand-new account has liked nothing yet.
    start = request(client, "GET", path, token=reader["token"]).json()
    assert start["liked"] is False
    assert start["favorited"] is False

    request(client, "POST", f"/api/v1/stories/{story_id}/like", token=reader["token"])
    request(client, "POST", f"/api/v1/stories/{story_id}/favorite", token=reader["token"])

    mine = request(client, "GET", path, token=reader["token"])
    assert mine.json()["liked"] is True
    assert mine.json()["favorited"] is True
    assert mine.json()["like_count"] == baseline_likes + 1

    # Somebody else sees the same counters but their own (empty) flags.
    other = request(client, "GET", path, token=author["token"])
    assert other.json()["liked"] is False
    assert other.json()["like_count"] == baseline_likes + 1

    # The flags must survive a second read: the UI seeds from this alone.
    again = request(client, "GET", path, token=reader["token"])
    assert again.json()["liked"] is True
    assert again.json()["favorited"] is True


def test_story_social_state_includes_the_author_follow(
    client: httpx.Client,
    published: dict[str, Any],
    author: dict[str, Any],
) -> None:
    story_id = published["story"]["id"]
    author_id = published["story"]["author_id"]
    path = f"/api/v1/stories/{story_id}/social"
    follower = register(client, prefix="e2e_state_follower")

    start = request(client, "GET", path, token=follower["token"]).json()
    assert start["followed"] is False
    baseline = start["follower_count"]

    request(client, "POST", f"/api/v1/users/{author_id}/follow", token=follower["token"])
    state = request(client, "GET", path, token=follower["token"]).json()
    assert state["followed"] is True
    assert state["follower_count"] == baseline + 1

    # Self-follow cannot exist, so the author's own view is never "following".
    own = request(client, "GET", path, token=author["token"]).json()
    assert own["followed"] is False
    assert own["follower_count"] == baseline + 1


def test_user_social_state_reports_follow_only(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    path = f"/api/v1/users/{author['id']}/social"
    follower = register(client, prefix="e2e_profile_follower")

    anonymous = request(client, "GET", path)
    assert anonymous.status_code == 200, anonymous.text
    assert anonymous.json()["followed"] is False
    baseline = anonymous.json()["follower_count"]

    request(client, "POST", f"/api/v1/users/{author['id']}/follow", token=follower["token"])
    mine = request(client, "GET", path, token=follower["token"]).json()
    assert mine["followed"] is True
    assert mine["follower_count"] == baseline + 1

    assert_error(request(client, "GET", "/api/v1/users/999999999/social"), 404, "NOT_FOUND")


def test_story_social_state_hides_unpublished_stories(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    draft = create_story(client, author["token"])
    assert_error(
        request(client, "GET", f"/api/v1/stories/{draft['id']}/social"), 404, "NOT_FOUND"
    )
    assert_error(
        request(client, "GET", "/api/v1/stories/999999999/social"), 404, "NOT_FOUND"
    )


def test_follow_toggles_and_rejects_self(
    client: httpx.Client, reader: dict[str, Any], author: dict[str, Any]
) -> None:
    followed = request(
        client, "POST", f"/api/v1/users/{author['id']}/follow", token=reader["token"]
    )
    assert followed.status_code == 200, followed.text
    assert followed.json()["followed"] is True

    followers = request(client, "GET", f"/api/v1/users/{author['id']}/followers")
    assert followers.status_code == 200, followers.text
    # The list answers public profiles (not bare ids), so a page can render it directly.
    assert reader["username"] in [row["username"] for row in followers.json()]
    assert "email" not in followers.json()[0]

    following = request(client, "GET", f"/api/v1/users/{reader['id']}/following")
    assert following.status_code == 200
    assert author["username"] in [row["username"] for row in following.json()]

    assert_error(
        request(client, "POST", f"/api/v1/users/{reader['id']}/follow", token=reader["token"]),
        422,
        "VALIDATION_ERROR",
    )

    assert_error(
        request(client, "POST", "/api/v1/users/999999999/follow", token=reader["token"]),
        404,
        "NOT_FOUND",
    )

    unfollowed = request(
        client, "POST", f"/api/v1/users/{author['id']}/follow", token=reader["token"]
    )
    assert unfollowed.json()["followed"] is False


def test_comment_lifecycle(
    client: httpx.Client, published: dict[str, Any], reader: dict[str, Any], author: dict[str, Any]
) -> None:
    story_id = published["story"]["id"]
    chapter_id = published["chapter"]["id"]
    path = f"/api/v1/stories/{story_id}/chapters/{chapter_id}/comments"

    created = request(
        client, "POST", path, token=reader["token"], json={"content": "Great chapter!"}
    )
    assert created.status_code == 201, created.text
    comment = created.json()
    assert comment["author_id"] == reader["id"]
    # ADR-138: the thread names its readers — the account id alone is not a name.
    assert comment["author_username"] == reader["username"]
    assert comment["author_display_name"] == reader["username"]

    listed = request(client, "GET", path)
    assert listed.status_code == 200
    assert comment["id"] in {item["id"] for item in listed.json()}
    # ADR-138: the list reports its total in the header, like every other list.
    baseline_total = int(listed.headers["x-total-count"])
    assert baseline_total >= 1

    # A reply is counted in the same total and carries its root id.
    reply = request(
        client,
        "POST",
        path,
        token=author["token"],
        json={"content": "Glad you liked it", "parent_id": comment["id"]},
    )
    assert reply.status_code == 201, reply.text
    reply_id = reply.json()["id"]
    assert reply.json()["parent_id"] == comment["id"]
    with_reply = request(client, "GET", path)
    assert {comment["id"], reply_id} <= {item["id"] for item in with_reply.json()}
    assert int(with_reply.headers["x-total-count"]) == baseline_total + 1

    edited = request(
        client,
        "PATCH",
        f"/api/v1/comments/{comment['id']}",
        token=reader["token"],
        json={"content": "Edited opinion"},
    )
    assert edited.status_code == 200
    assert edited.json()["content"] == "Edited opinion"
    assert edited.json()["is_edited"] is True

    assert_error(
        request(
            client,
            "PATCH",
            f"/api/v1/comments/{comment['id']}",
            token=author["token"],
            json={"content": "Hijacked"},
        ),
        403,
        "FORBIDDEN",
    )
    assert_error(
        request(client, "DELETE", f"/api/v1/comments/{comment['id']}", token=author["token"]),
        403,
        "FORBIDDEN",
    )

    deleted = request(
        client, "DELETE", f"/api/v1/comments/{comment['id']}", token=reader["token"]
    )
    assert deleted.status_code == 200
    remaining = request(client, "GET", path)
    remaining_ids = {item["id"] for item in remaining.json()}
    assert comment["id"] not in remaining_ids
    # The reply goes with its root: the API soft-deletes the branch, so the database and the
    # thread agree instead of hiding orphaned rows (ADR-138).
    assert reply_id not in remaining_ids
    # The baseline included the root itself; removing the branch takes both rows out of the total.
    assert int(remaining.headers["x-total-count"]) == baseline_total - 1


def test_comments_require_a_published_chapter(
    client: httpx.Client, author: dict[str, Any], reader: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"])
    path = f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}/comments"

    assert_error(
        request(client, "POST", path, token=reader["token"], json={"content": "Too early"}),
        404,
        "NOT_FOUND",
    )
    # The read path runs the same visibility check (ADR-138): an id must not be a way into the
    # thread of a chapter that is not live.
    assert_error(request(client, "GET", path), 404, "NOT_FOUND")


def test_the_thread_stops_answering_when_the_story_is_unpublished(
    client: httpx.Client,
    author: dict[str, Any],
    admin: dict[str, Any],
) -> None:
    """ADR-138: `list_comments` skipped the check `create_comment` already made."""
    story = publish_story(client, author["token"], admin["token"])
    story_id = story["story"]["id"]
    chapter_id = story["chapter"]["id"]
    path = f"/api/v1/stories/{story_id}/chapters/{chapter_id}/comments"

    assert request(client, "GET", path).status_code == 200

    unpublish = request(
        client, "POST", f"/api/v1/stories/{story_id}/unpublish", token=author["token"]
    )
    assert unpublish.status_code == 200, unpublish.text

    assert_error(request(client, "GET", path), 404, "NOT_FOUND")
    assert_error(request(client, "GET", path, token=admin["token"]), 404, "NOT_FOUND")


def test_a_block_stops_commenting_and_following(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The blocked-users page promises this; before ADR-138 nothing enforced it."""
    owner = register(client, prefix="e2e_block_owner")
    reader = register(client, prefix="e2e_block_reader")
    story = publish_story(client, owner["token"], admin["token"])
    story_id = story["story"]["id"]
    chapter_id = story["chapter"]["id"]
    path = f"/api/v1/stories/{story_id}/chapters/{chapter_id}/comments"

    # Before the block both interactions work.
    written = request(client, "POST", path, token=reader["token"], json={"content": "First!"})
    assert written.status_code == 201, written.text
    followed = request(
        client, "POST", f"/api/v1/users/{owner['id']}/follow", token=reader["token"]
    )
    assert followed.status_code == 200, followed.text
    # Back to unfollowed, so the state after the block is proved by the refusal alone.
    request(client, "POST", f"/api/v1/users/{owner['id']}/follow", token=reader["token"])

    blocked = request(client, "POST", f"/api/v1/blocklist/{reader['id']}", token=owner["token"])
    assert blocked.status_code == 200, blocked.text

    assert_error(
        request(client, "POST", path, token=reader["token"], json={"content": "Let me in"}),
        403,
        "FORBIDDEN",
    )
    assert_error(
        request(client, "POST", f"/api/v1/users/{owner['id']}/follow", token=reader["token"]),
        403,
        "FORBIDDEN",
    )
    # Symmetric: the blocker cannot reach the blocked account through the same doors either.
    assert_error(
        request(client, "POST", f"/api/v1/users/{reader['id']}/follow", token=owner["token"]),
        403,
        "FORBIDDEN",
    )

    # Lifting the block restores both, so the refusal was the block and not a state change.
    unblocked = request(
        client, "DELETE", f"/api/v1/blocklist/{reader['id']}", token=owner["token"]
    )
    assert unblocked.status_code == 200
    restored = request(client, "POST", path, token=reader["token"], json={"content": "Back"})
    assert restored.status_code == 201, restored.text
    refollowed = request(
        client, "POST", f"/api/v1/users/{owner['id']}/follow", token=reader["token"]
    )
    assert refollowed.status_code == 200, refollowed.text


def test_reading_progress_is_recorded(
    client: httpx.Client, published: dict[str, Any], reader: dict[str, Any]
) -> None:
    story_id = published["story"]["id"]
    chapter_id = published["chapter"]["id"]
    path = f"/api/v1/reading-progress/{story_id}/{chapter_id}"

    response = request(client, "PATCH", path, token=reader["token"], json={"position": 42})
    assert response.status_code == 200, response.text
    assert response.json()["position"] == 42

    updated = request(client, "PATCH", path, token=reader["token"], json={"position": 77})
    assert updated.json()["position"] == 77

    assert_error(request(client, "PATCH", path, json={"position": 1}), 401, "UNAUTHORIZED")
    assert_error(
        request(client, "PATCH", path, token=reader["token"], json={"position": -5}),
        422,
        "VALIDATION_ERROR",
    )


def test_notifications_are_private(
    client: httpx.Client, published: dict[str, Any], author: dict[str, Any], reader: dict[str, Any]
) -> None:
    story_id = published["story"]["id"]
    chapter_id = published["chapter"]["id"]
    request(
        client,
        "POST",
        f"/api/v1/stories/{story_id}/chapters/{chapter_id}/comments",
        token=reader["token"],
        json={"content": "Notification trigger"},
    )

    own = request(client, "GET", "/api/v1/notifications", token=author["token"])
    assert own.status_code == 200, own.text
    notifications = own.json()
    assert any(item["type"] == "story_approved" for item in notifications)

    target = notifications[0]["id"]
    marked = request(
        client, "PATCH", f"/api/v1/notifications/{target}/read", token=author["token"]
    )
    assert marked.status_code == 200

    # Somebody else's notification id is a 404, never a hint that it exists.
    assert_error(
        request(client, "PATCH", f"/api/v1/notifications/{target}/read", token=reader["token"]),
        404,
        "NOT_FOUND",
    )
    assert_error(request(client, "GET", "/api/v1/notifications"), 401, "UNAUTHORIZED")


def test_notification_badge_and_bulk_read(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The header badge counts the caller's unread rows and `read-all` clears exactly those."""
    from support import publish_story

    # A dedicated account keeps the numbers independent from other tests' notifications.
    account = register(client, prefix="e2e_notif")
    publish_story(client, account["token"], admin["token"])

    before = request(client, "GET", "/api/v1/notifications/unread-count", token=account["token"])
    assert before.status_code == 200, before.text
    unread_total = before.json()["count"]
    assert unread_total >= 1, before.text

    everyone = request(client, "GET", "/api/v1/notifications", token=account["token"]).json()
    unread = request(
        client,
        "GET",
        "/api/v1/notifications",
        token=account["token"],
        params={"unread_only": True},
    ).json()
    assert len(unread) == unread_total
    assert all(item["is_read"] is False for item in unread)
    assert len(unread) <= len(everyone)

    # The badge of an unrelated account must survive the bulk call below untouched.
    stranger_before = request(
        client, "GET", "/api/v1/notifications/unread-count", token=admin["token"]
    ).json()["count"]

    marked = request(client, "PATCH", "/api/v1/notifications/read-all", token=account["token"])
    assert marked.status_code == 200, marked.text
    assert marked.json()["updated"] == unread_total

    after = request(client, "GET", "/api/v1/notifications/unread-count", token=account["token"])
    assert after.json()["count"] == 0
    assert (
        request(
            client,
            "GET",
            "/api/v1/notifications",
            token=account["token"],
            params={"unread_only": True},
        ).json()
        == []
    )

    # Idempotent: a second call flips nothing.
    again = request(client, "PATCH", "/api/v1/notifications/read-all", token=account["token"])
    assert again.json()["updated"] == 0

    stranger_after = request(
        client, "GET", "/api/v1/notifications/unread-count", token=admin["token"]
    ).json()["count"]
    assert stranger_after == stranger_before


def test_notification_summary_requires_a_session(client: httpx.Client) -> None:
    for method, path in (
        ("GET", "/api/v1/notifications/unread-count"),
        ("PATCH", "/api/v1/notifications/read-all"),
    ):
        assert_error(request(client, method, path), 401, "UNAUTHORIZED")


def test_blocklist_lifecycle(
    client: httpx.Client, reader: dict[str, Any], author: dict[str, Any]
) -> None:
    blocked = request(client, "POST", f"/api/v1/blocklist/{author['id']}", token=reader["token"])
    assert blocked.status_code == 200, blocked.text

    listed = request(client, "GET", "/api/v1/blocklist", token=reader["token"])
    assert author["id"] in listed.json()

    assert_error(
        request(client, "POST", f"/api/v1/blocklist/{reader['id']}", token=reader["token"]),
        422,
        "VALIDATION_ERROR",
    )
    assert_error(
        request(client, "POST", "/api/v1/blocklist/999999999", token=reader["token"]),
        404,
        "NOT_FOUND",
    )

    removed = request(
        client, "DELETE", f"/api/v1/blocklist/{author['id']}", token=reader["token"]
    )
    assert removed.status_code == 200
    remaining = request(client, "GET", "/api/v1/blocklist", token=reader["token"])
    assert author["id"] not in remaining.json()
