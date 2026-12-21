"""The paywall: a paid chapter's body must never leave the server unpaid (B-88).

The single-chapter read has always answered `402 CHAPTER_LOCKED` for a chapter nobody bought. The
table of contents did not: it mapped every published row through `ChapterListDto::from_row`, which
sets `content`, so one anonymous request to `GET /stories/{id}/chapters` returned the whole text of
every paid chapter in the story.

These specs pin both halves of the rule, and — because the fix has to keep the table of contents
useful — that the metadata a reader needs (title, ordering, word count, price) is still there.
"""

from __future__ import annotations

import uuid
from typing import Any

import httpx
from support import (
    assert_error,
    create_chapter,
    create_story,
    register,
    request,
    submit_story,
)

PAID_PRICE = 40
PAID_BODY = "PAID-BODY-MARKER the text a reader has to buy before reading it."


def _publish_paid_story(
    client: httpx.Client, author_token: str, admin_token: str
) -> dict[str, Any]:
    """A published story with one free chapter and one paid chapter.

    The free chapter exists so the assertions cannot pass by an accidental empty list: the reader
    must still receive its body.
    """
    story = create_story(client, author_token)
    free = create_chapter(client, author_token, story["id"], content="The free opening chapter.")
    paid = create_chapter(
        client,
        author_token,
        story["id"],
        title="The paid one",
        content=PAID_BODY,
        is_free=False,
        price_coins=PAID_PRICE,
    )
    submit_story(client, author_token, story["id"])
    approved = request(
        client,
        "POST",
        f"/api/v1/moderation/queue/{story['id']}/approve",
        token=admin_token,
    )
    assert approved.status_code == 200, approved.text
    return {"story": story, "free": free, "paid": paid}


def _listing(client: httpx.Client, story_id: int, token: str | None = None) -> list[dict[str, Any]]:
    response = request(client, "GET", f"/api/v1/stories/{story_id}/chapters", token=token)
    assert response.status_code == 200, response.text
    return response.json()


def _row(rows: list[dict[str, Any]], chapter_id: int) -> dict[str, Any]:
    return next(row for row in rows if row["id"] == chapter_id)


def test_anonymous_list_carries_no_paid_body(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """The reproduction from the audit: 402 for one chapter, no body in the list."""
    fixture = _publish_paid_story(client, author["token"], admin["token"])
    story_id = fixture["story"]["id"]
    paid_id = fixture["paid"]["id"]
    free_id = fixture["free"]["id"]

    locked = request(client, "GET", f"/api/v1/stories/{story_id}/chapters/{paid_id}")
    assert_error(locked, 402, "CHAPTER_LOCKED")

    rows = _listing(client, story_id)
    paid_row = _row(rows, paid_id)
    free_row = _row(rows, free_id)

    assert paid_row["content"] is None, "a paid body reached an anonymous reader"
    assert paid_row["is_in_review"] is False, "a locked row is not a placeholder"
    # The metadata the table of contents needs survives, or the page cannot show the price.
    assert paid_row["title"] == "The paid one"
    assert paid_row["price_coins"] == PAID_PRICE
    assert paid_row["is_free"] is False
    assert paid_row["word_count"] > 0

    # The free chapter is unaffected: this is a paywall, not a blackout.
    assert free_row["content"] == "The free opening chapter."


def test_a_bought_chapter_appears_with_its_body(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """A reader who paid sees the body in the list — the rule is ownership, not anonymity."""
    fixture = _publish_paid_story(client, author["token"], admin["token"])
    story_id = fixture["story"]["id"]
    paid_id = fixture["paid"]["id"]

    buyer = register(client, prefix="e2e_paywall")
    purchase = request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=buyer["token"],
        json={"coins": 100, "idempotency_key": uuid.uuid4().hex},
    )
    assert purchase.status_code == 201, purchase.text
    unlock = request(
        client,
        "POST",
        f"/api/v1/stories/{story_id}/chapters/{paid_id}/unlock",
        token=buyer["token"],
    )
    assert unlock.status_code == 200, unlock.text
    assert unlock.json()["already_unlocked"] is False

    paid_row = _row(_listing(client, story_id, buyer["token"]), paid_id)
    assert paid_row["content"] == PAID_BODY


def test_an_unpaid_signed_in_reader_still_gets_no_body(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """Signing in is not buying: a token alone must not open the paywall."""
    fixture = _publish_paid_story(client, author["token"], admin["token"])
    story_id = fixture["story"]["id"]
    paid_id = fixture["paid"]["id"]

    other = register(client, prefix="e2e_paywall")
    rows = _listing(client, story_id, other["token"])
    assert _row(rows, paid_id)["content"] is None


def test_the_author_and_staff_keep_the_body(
    client: httpx.Client,
    author: dict[str, Any],
    admin: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """Authoring and moderation need the text, so those two viewers are exempt on purpose."""
    fixture = _publish_paid_story(client, author["token"], admin["token"])
    story_id = fixture["story"]["id"]
    paid_id = fixture["paid"]["id"]

    for token in (author["token"], admin["token"], moderator["token"]):
        paid_row = _row(_listing(client, story_id, token), paid_id)
        assert paid_row["content"] == PAID_BODY


def test_the_reader_is_not_asked_to_pay_twice_after_unlocking(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> None:
    """`already_unlocked` and the single-chapter read agree with what the list says."""
    fixture = _publish_paid_story(client, author["token"], admin["token"])
    story_id = fixture["story"]["id"]
    paid_id = fixture["paid"]["id"]

    buyer = register(client, prefix="e2e_paywall")
    request(
        client,
        "POST",
        "/api/v1/wallet/purchase",
        token=buyer["token"],
        json={"coins": 100, "idempotency_key": uuid.uuid4().hex},
    )
    first = request(
        client,
        "POST",
        f"/api/v1/stories/{story_id}/chapters/{paid_id}/unlock",
        token=buyer["token"],
    )
    assert first.status_code == 200, first.text

    again = request(
        client,
        "POST",
        f"/api/v1/stories/{story_id}/chapters/{paid_id}/unlock",
        token=buyer["token"],
    )
    assert again.status_code == 200, again.text
    assert again.json()["already_unlocked"] is True

    read = request(
        client,
        "GET",
        f"/api/v1/stories/{story_id}/chapters/{paid_id}",
        token=buyer["token"],
    )
    assert read.status_code == 200, read.text
    assert read.json()["content"] == PAID_BODY
    assert _row(_listing(client, story_id, buyer["token"]), paid_id)["content"] == PAID_BODY
