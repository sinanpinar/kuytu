"""`stories.word_count` is a denormalised total, so it needs an invariant test.

The same refresh logic lived in three services (`chapter.py`, `review.py`, `moderation.py`) and the
copy in a service that forgot to call it is exactly how the counter drifts. These tests assert the
*invariant* — `stories.word_count` equals the sum over the chapters a reader can see — after every
path that can change either side, rather than asserting a number a particular code path happened to
write.
"""

from __future__ import annotations

from typing import Any

import httpx
import pytest

from support import (
    assert_error,
    create_chapter,
    create_story,
    request,
    unique,
)

CHAPTERS = "/api/v1/stories/{story_id}/chapters"
STORY = "/api/v1/stories/{story_id}"


def _story_word_count(client: httpx.Client, token: str, story_id: int) -> int:
    """The counter the API reports for a story."""
    response = request(client, "GET", STORY.format(story_id=story_id), token=token)
    assert response.status_code == 200, response.text
    return int(response.json()["word_count"])


def _visible_chapter_total(client: httpx.Client, token: str, story_id: int) -> int:
    """The sum the counter is supposed to equal.

    The rule depends on the story, and the author's chapter list is *not* the sum: a published story
    counts only its published chapters, so a chapter back in review appears in the list with its real
    word count while it contributes nothing to the public total. Read the story's status first, then
    apply the same rule the service does.
    """
    response = request(client, "GET", STORY.format(story_id=story_id), token=token)
    assert response.status_code == 200, response.text
    published_only = response.json()["status"] == "published"

    listing = request(client, "GET", CHAPTERS.format(story_id=story_id), token=token)
    assert listing.status_code == 200, listing.text
    return sum(
        int(chapter["word_count"])
        for chapter in listing.json()
        if not published_only or chapter["status"] == "published"
    )


def _assert_word_count_invariant(client: httpx.Client, token: str, story_id: int) -> None:
    """The counter must equal the sum over the chapters a reader can see."""
    expected = _visible_chapter_total(client, token, story_id)
    assert _story_word_count(client, token, story_id) == expected


def test_word_count_follows_creation_and_editing(client: httpx.Client, author: dict[str, Any]) -> None:
    story = create_story(client, author["token"])
    assert _story_word_count(client, author["token"], story["id"]) == 0

    first = create_chapter(client, author["token"], story["id"], content="one two three")
    assert first["word_count"] == 3
    _assert_word_count_invariant(client, author["token"], story["id"])

    create_chapter(client, author["token"], story["id"], content="four five")
    _assert_word_count_invariant(client, author["token"], story["id"])
    assert _story_word_count(client, author["token"], story["id"]) == 5

    edited = request(
        client,
        "PATCH",
        f"{CHAPTERS.format(story_id=story['id'])}/{first['id']}",
        token=author["token"],
        json={"content": "a b c d e f"},
    )
    assert edited.status_code == 200, edited.text
    _assert_word_count_invariant(client, author["token"], story["id"])
    assert _story_word_count(client, author["token"], story["id"]) == 8


def test_word_count_drops_when_a_chapter_is_deleted(
    client: httpx.Client, author: dict[str, Any]
) -> None:
    """A deleted chapter must not keep inflating the counter.

    This is the path the duplicated logic was most likely to miss: the chapter disappears from the
    list, so a stale counter is invisible until someone reads the story detail.
    """
    story = create_story(client, author["token"])
    keep = create_chapter(client, author["token"], story["id"], content="one two three")
    doomed = create_chapter(client, author["token"], story["id"], content="four five six")

    assert _story_word_count(client, author["token"], story["id"]) == 6

    deleted = request(
        client,
        "DELETE",
        f"{CHAPTERS.format(story_id=story['id'])}/{doomed['id']}",
        token=author["token"],
    )
    assert deleted.status_code == 200, deleted.text

    _assert_word_count_invariant(client, author["token"], story["id"])
    assert _story_word_count(client, author["token"], story["id"]) == keep["word_count"]


def test_word_count_survives_a_review_round_trip(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    """Submitting, approving and re-editing must leave the counter correct.

    A published story counts only published chapters, so the review decisions change which side of
    the sum a chapter falls on — the copies of the logic in `review.py` and `moderation.py` had to
    agree with the one in `chapter.py` for this to hold.
    """
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"], content="one two three four")
    _assert_word_count_invariant(client, author["token"], story["id"])
    assert _story_word_count(client, author["token"], story["id"]) == 4

    submitted = request(
        client, "POST", f"{STORY.format(story_id=story['id'])}/submit", token=author["token"]
    )
    assert submitted.status_code == 200, submitted.text
    _assert_word_count_invariant(client, author["token"], story["id"])

    approved = request(
        client,
        "POST",
        f"/api/v1/moderation/queue/{story['id']}/approve",
        token=moderator["token"],
    )
    assert approved.status_code == 200, approved.text
    assert approved.json()["status"] == "published"
    _assert_word_count_invariant(client, author["token"], story["id"])
    assert _story_word_count(client, author["token"], story["id"]) == 4

    # An edit of a published chapter sends it back to review; the invariant must still hold.
    reopened = request(
        client,
        "PATCH",
        f"{CHAPTERS.format(story_id=story['id'])}/{chapter['id']}",
        token=author["token"],
        json={"content": "a b c d e"},
    )
    assert reopened.status_code == 200, reopened.text
    _assert_word_count_invariant(client, author["token"], story["id"])
