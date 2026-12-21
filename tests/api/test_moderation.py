"""Review queue, report workflows, sanctions, banned terms and the audit log."""

from __future__ import annotations

from datetime import UTC, datetime, timedelta
from typing import Any

import httpx
import redis
from dbtools import create_session
from sqlalchemy import text
from support import (
    assert_error,
    create_chapter,
    create_story,
    login,
    publish_story,
    register,
    request,
    submit_story,
    unique,
)


def test_queue_total_and_all_filter_are_paginated(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    story = create_story(client, author["token"], title=f"e2e_total {unique()}")
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])

    first = request(
        client,
        "GET",
        "/api/v1/moderation/queue",
        token=moderator["token"],
        params={
            "ai_status": "all",
            "sort": "newest",
            "include_counts": True,
            "limit": 1,
            "skip": 0,
        },
    )
    assert first.status_code == 200, first.text
    body = first.json()
    assert isinstance(body, dict)
    assert body["total"] >= 1
    assert len(body["items"]) == 1

    second = request(
        client,
        "GET",
        "/api/v1/moderation/queue",
        token=moderator["token"],
        params={
            "ai_status": "all",
            "sort": "newest",
            "include_counts": True,
            "limit": 1,
            "skip": 1,
        },
    )
    assert second.status_code == 200, second.text
    other = second.json()
    assert other["total"] == body["total"]
    if body["total"] > 1:
        assert other["items"][0]["id"] != body["items"][0]["id"]


def test_queue_lists_submitted_stories(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])

    # The queue is paginated (20 per page, oldest first by default), so ask for the newest page:
    # a busy database must not make this test look like a missing case.
    queue = request(
        client,
        "GET",
        "/api/v1/moderation/queue",
        token=moderator["token"],
        params={"sort": "newest"},
    )
    assert queue.status_code == 200, queue.text
    item = next((entry for entry in queue.json() if entry["id"] == story["id"]), None)
    assert item is not None
    assert item["status"] == "pending_review"
    assert item["author_id"] == author["id"]


def test_approve_publishes_the_story_and_its_chapters(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])

    approved = request(
        client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", token=moderator["token"]
    )
    assert approved.status_code == 200, approved.text
    assert approved.json()["status"] == "published"
    assert approved.json()["published_at"] is not None

    chapters = request(client, "GET", f"/api/v1/stories/{story['id']}/chapters")
    assert chapters.status_code == 200
    published = {item["id"]: item for item in chapters.json()}
    assert published[chapter["id"]]["status"] == "published"

    assert request(client, "GET", f"/api/v1/stories/{story['id']}").status_code == 200


def test_approving_a_non_pending_story_is_rejected(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    response = request(
        client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", token=moderator["token"]
    )
    assert_error(response, 422, "VALIDATION_ERROR")


def test_reject_explains_why_and_the_author_can_resubmit(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])

    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/moderation/queue/{story['id']}/reject",
            token=moderator["token"],
            json={"reason": ""},
        ),
        422,
        "VALIDATION_ERROR",
    )

    rejected = request(
        client,
        "POST",
        f"/api/v1/moderation/queue/{story['id']}/reject",
        token=moderator["token"],
        json={"reason": "Please tone down chapter one."},
    )
    assert rejected.status_code == 200, rejected.text
    assert rejected.json()["status"] == "rejected"
    assert rejected.json()["reject_reason"] == "Please tone down chapter one."

    # A rejected story is editable again and can be sent back for review.
    edited = request(
        client,
        "PATCH",
        f"/api/v1/stories/{story['id']}",
        token=author["token"],
        json={"title": f"{unique('e2e_fixed')}"},
    )
    assert edited.status_code == 200, edited.text
    resubmitted = submit_story(client, author["token"], story["id"])
    assert resubmitted["status"] == "pending_review"
    assert resubmitted["reject_reason"] is None


def test_unpublish_removes_a_story_from_the_public(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])
    request(
        client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", token=moderator["token"]
    )

    assert request(client, "GET", f"/api/v1/stories/{story['id']}").status_code == 200

    unpublished = request(
        client,
        "POST",
        f"/api/v1/moderation/queue/{story['id']}/unpublish",
        token=moderator["token"],
        json={"reason": "Copyright claim under review."},
    )
    assert unpublished.status_code == 200, unpublished.text
    assert unpublished.json()["status"] == "unpublished"
    assert request(client, "GET", f"/api/v1/stories/{story['id']}").status_code == 404


def test_moderator_can_unpublish_a_live_chapter(
    client: httpx.Client,
    author: dict[str, Any],
    moderator: dict[str, Any],
    reader: dict[str, Any],
) -> None:
    """The case page (not just the queue row) can take a published chapter down.

    `POST /moderation/chapters/{id}/unpublish` existed but no screen called it, so a moderator
    reading the chapter could only approve or reject — a live chapter could not be removed from
    the page that showed why it should be.
    """
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])
    approved = request(
        client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", token=moderator["token"]
    )
    assert approved.status_code == 200, approved.text

    live = request(
        client,
        "GET",
        f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}",
        token=reader["token"],
    )
    assert live.status_code == 200, live.text
    assert live.json()["status"] == "published"

    # The reason is mandatory: the decision is audited and the author reads it.
    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/moderation/chapters/{chapter['id']}/unpublish",
            token=moderator["token"],
            json={},
        ),
        422,
        "VALIDATION_ERROR",
    )

    unpublished = request(
        client,
        "POST",
        f"/api/v1/moderation/chapters/{chapter['id']}/unpublish",
        token=moderator["token"],
        json={"reason": "A reader report is under review."},
    )
    assert unpublished.status_code == 200, unpublished.text
    assert unpublished.json()["status"] == "unpublished"

    gone = request(
        client,
        "GET",
        f"/api/v1/stories/{story['id']}/chapters/{chapter['id']}",
        token=reader["token"],
    )
    assert gone.status_code == 404

    # Only a moderator scope may do this.
    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/moderation/chapters/{chapter['id']}/unpublish",
            token=reader["token"],
            json={"reason": "Not allowed."},
        ),
        403,
        "FORBIDDEN",
    )


def test_author_cannot_moderate(client: httpx.Client, author: dict[str, Any]) -> None:
    story = create_story(client, author["token"])
    assert_error(
        request(client, "GET", "/api/v1/moderation/queue", token=author["token"]),
        403,
        "FORBIDDEN",
    )
    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/moderation/queue/{story['id']}/approve",
            token=author["token"],
        ),
        403,
        "FORBIDDEN",
    )


def test_audit_log_records_moderator_actions(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any], admin: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])
    request(
        client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", token=moderator["token"]
    )

    entries = request(
        client, "GET", "/api/v1/admin/audit-log", params={"limit": 50}, token=admin["token"]
    )
    assert entries.status_code == 200, entries.text
    assert any(
        entry["action"] == "story_approve" and entry["target_id"] == story["id"]
        for entry in entries.json()
    )


# ── A record retired between submission and approval (B-84) ────────────
# Publishing does not re-validate the taxonomy, and a moderator cannot reach the taxonomy endpoints
# (admin-only), so approving prunes what went stale instead of refusing and locking them out.


def _prune_fixture(
    client: httpx.Client, author: dict[str, Any], admin: dict[str, Any]
) -> tuple[dict[str, Any], dict[str, Any], dict[str, Any]]:
    """A story pending review that carries a category and a tag, both then retired."""
    slug = unique("e2e-prune").replace("_", "-")
    category = request(
        client,
        "POST",
        "/api/v1/categories",
        token=admin["token"],
        json={"name": f"E2E Prune {slug}", "slug": slug},
    ).json()
    tag_slug = unique("e2e-prunetag").replace("_", "-")
    tag = request(
        client,
        "POST",
        "/api/v1/tags",
        token=admin["token"],
        json={"name": f"E2E Prune Tag {tag_slug}", "slug": tag_slug},
    ).json()

    story = create_story(
        client,
        author["token"],
        category_ids=[category["id"]],
        tag_ids=[tag["id"]],
    )
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])

    for path, record_id in (("categories", category["id"]), ("tags", tag["id"])):
        off = request(
            client,
            "PATCH",
            f"/api/v1/{path}/{record_id}",
            token=admin["token"],
            json={"is_active": False},
        )
        assert off.status_code == 200, off.text
    return story, category, tag


def test_approval_prunes_a_record_retired_after_submission(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any], admin: dict[str, Any]
) -> None:
    story, category, tag = _prune_fixture(client, author, admin)

    approved = request(
        client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", token=moderator["token"]
    )
    assert approved.status_code == 200, approved.text
    body = approved.json()
    assert body["status"] == "published"
    assert body["categories"] == []
    assert body["tags"] == []

    # The retired records are untouched: pruning removes the assignment, not the category itself.
    still_there = request(client, "GET", "/api/v1/admin/categories", token=admin["token"])
    assert still_there.status_code == 200
    row = next(item for item in still_there.json() if item["id"] == category["id"])
    assert row["is_active"] is False
    tag_rows = request(client, "GET", "/api/v1/admin/tags", token=admin["token"]).json()
    assert next(item for item in tag_rows if item["id"] == tag["id"])["is_active"] is False

    # And the decision is auditable.
    entries = request(
        client, "GET", "/api/v1/admin/audit-log", params={"limit": 50}, token=admin["token"]
    ).json()
    prune = next(
        entry
        for entry in entries
        if entry["action"] == "story_approve_taxonomy_pruned" and entry["target_id"] == story["id"]
    )
    assert category["slug"] in prune["details"]["categories"]
    assert tag["slug"] in prune["details"]["tags"]


def test_a_clean_approval_writes_no_prune_entry(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any], admin: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    create_chapter(client, author["token"], story["id"])
    submit_story(client, author["token"], story["id"])
    approved = request(
        client, "POST", f"/api/v1/moderation/queue/{story['id']}/approve", token=moderator["token"]
    )
    assert approved.status_code == 200, approved.text

    entries = request(
        client, "GET", "/api/v1/admin/audit-log", params={"limit": 50}, token=admin["token"]
    ).json()
    assert not any(
        entry["action"] == "story_approve_taxonomy_pruned" and entry["target_id"] == story["id"]
        for entry in entries
    )


def test_banned_terms_block_new_content(
    client: httpx.Client,
    author: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    term = unique("e2ebanned")
    created = request(
        client,
        "POST",
        "/api/v1/admin/banned-terms",
        token=moderator["token"],
        json={"term": term, "is_regex": False},
    )
    assert created.status_code == 201, created.text

    blocked = request(
        client,
        "POST",
        "/api/v1/stories",
        token=author["token"],
        json={"title": f"Story about {term}", "description": "x"},
    )
    assert_error(blocked, 422, "VALIDATION_ERROR")

    listed = request(client, "GET", "/api/v1/admin/banned-terms", token=moderator["token"])
    assert created.json()["id"] in {item["id"] for item in listed.json()}

    removed = request(
        client,
        "DELETE",
        f"/api/v1/admin/banned-terms/{created.json()['id']}",
        token=moderator["token"],
    )
    assert removed.status_code == 200

    # A clean story is still accepted afterwards.
    assert create_story(client, author["token"])["status"] == "draft"


def test_content_reports_workflow(
    client: httpx.Client,
    published: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    story_id = published["story"]["id"]
    created = request(
        client,
        "POST",
        "/api/v1/reports/content",
        token=reader["token"],
        json={
            "target_type": "story",
            "target_id": story_id,
            "policy_clause": "3.1",
            "reason": "This story violates the content policy.",
        },
    )
    assert created.status_code == 201, created.text
    report_id = created.json()["id"]
    assert created.json()["status"] == "open"

    assert_error(
        request(
            client,
            "POST",
            "/api/v1/reports/content",
            token=reader["token"],
            json={
                "target_type": "story",
                "target_id": 999_999_999,
                "policy_clause": "3.1",
                "reason": "Ghost story.",
            },
        ),
        404,
        "NOT_FOUND",
    )

    listed = request(client, "GET", "/api/v1/reports/content", token=moderator["token"])
    assert report_id in {item["id"] for item in listed.json()}

    assert_error(
        request(
            client,
            "PATCH",
            f"/api/v1/reports/content/{report_id}",
            token=moderator["token"],
            json={"status": "bogus"},
        ),
        422,
        "VALIDATION_ERROR",
    )

    updated = request(
        client,
        "PATCH",
        f"/api/v1/reports/content/{report_id}",
        token=moderator["token"],
        json={"status": "resolved", "resolution_note": "Reviewed, no action needed."},
    )
    assert updated.status_code == 200, updated.text
    assert updated.json()["status"] == "resolved"
    assert updated.json()["handled_by_id"] == moderator["id"]


def _copyright_payload(story_id: int) -> dict[str, Any]:
    return {
        "target_type": "story",
        "target_id": story_id,
        "full_name": "Jane Rights",
        "contact_email": "jane@kuytu.dev",
        "copyright_work": "Original novel",
        "description": "The text is copied from my published novel.",
        "good_faith_statement": "I believe in good faith that this use is unauthorised.",
        "signature": "Jane Rights",
    }


def test_an_anonymous_rightsholder_can_file_a_copyright_notice(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    """F-96: the notice must not need an account.

    A rightsholder who has never signed up has to be able to send a takedown notice — that is the
    point of the route, and a DMCA safe harbour depends on it. The report carries the complainant's
    own name, address and signature, so nothing is lost by the absent session.
    """
    published = publish_story(client, author["token"], moderator["token"])
    story_id = published["story"]["id"]

    created = request(
        client, "POST", "/api/v1/reports/copyright", json=_copyright_payload(story_id)
    )
    assert created.status_code == 201, created.text
    body = created.json()
    assert body["reporter_id"] is None, "an anonymous notice names no account"
    assert body["full_name"] == "Jane Rights"
    assert body["status"] == "open"

    # The moderator can still triage it, and a takedown still unpublishes the story.
    takedown = request(
        client,
        "PATCH",
        f"/api/v1/reports/copyright/{body['id']}",
        token=moderator["token"],
        json={"status": "takedown", "resolution_note": "Valid claim from an anonymous notice."},
    )
    assert takedown.status_code == 200, takedown.text
    assert request(client, "GET", f"/api/v1/stories/{story_id}").status_code == 404


def test_a_signed_in_reporter_is_recorded_on_the_notice(
    client: httpx.Client, author: dict[str, Any], reader: dict[str, Any], moderator: dict[str, Any]
) -> None:
    """The session is optional, not ignored: repeat infringement is counted per account."""
    published = publish_story(client, author["token"], moderator["token"])
    created = request(
        client,
        "POST",
        "/api/v1/reports/copyright",
        token=reader["token"],
        json=_copyright_payload(published["story"]["id"]),
    )
    assert created.status_code == 201, created.text
    assert created.json()["reporter_id"] == reader["id"]


def test_an_anonymous_content_report_is_still_refused(client: httpx.Client) -> None:
    """Only copyright is open: a content report is a reader action the reader must own."""
    response = request(
        client,
        "POST",
        "/api/v1/reports/content",
        json={
            "target_type": "story",
            "target_id": 1,
            "policy_clause": "harassment",
            "reason": "Anonymous content reports are not a thing.",
        },
    )
    assert_error(response, 401, "UNAUTHORIZED")


def test_the_anonymous_case_is_in_the_moderation_queue(
    client: httpx.Client, author: dict[str, Any], moderator: dict[str, Any]
) -> None:
    """The queue names no reporter for an anonymous notice, and must not crash on the null."""
    published = publish_story(client, author["token"], moderator["token"])
    created = request(
        client,
        "POST",
        "/api/v1/reports/copyright",
        json=_copyright_payload(published["story"]["id"]),
    )
    assert created.status_code == 201, created.text

    queue = request(
        client, "GET", "/api/v1/moderation/queue?target_type=report", token=moderator["token"]
    )
    assert queue.status_code == 200, queue.text
    payload = queue.json()
    items = payload["items"] if isinstance(payload, dict) else payload
    anonymous = [item for item in items if item["id"] and item["author_id"] is None]
    assert anonymous, "the anonymous notice must appear with no reporter"


def test_copyright_takedown_unpublishes_the_story(
    client: httpx.Client, author: dict[str, Any], reader: dict[str, Any], moderator: dict[str, Any]
) -> None:
    # A story of its own: the takedown is destructive and must not touch the shared fixture.
    published = publish_story(client, author["token"], moderator["token"])
    story_id = published["story"]["id"]
    created = request(
        client,
        "POST",
        "/api/v1/reports/copyright",
        token=reader["token"],
        json={
            "target_type": "story",
            "target_id": story_id,
            "full_name": "Jane Rights",
            "contact_email": "jane@kuytu.dev",
            "copyright_work": "Original novel",
            "description": "The text is copied from my published novel.",
            "good_faith_statement": "I believe in good faith that this use is unauthorised.",
            "signature": "Jane Rights",
        },
    )
    assert created.status_code == 201, created.text

    takedown = request(
        client,
        "PATCH",
        f"/api/v1/reports/copyright/{created.json()['id']}",
        token=moderator["token"],
        json={"status": "takedown", "resolution_note": "Valid claim."},
    )
    assert takedown.status_code == 200, takedown.text
    assert takedown.json()["status"] == "takedown"
    assert request(client, "GET", f"/api/v1/stories/{story_id}").status_code == 404


def test_error_report_workflow(
    client: httpx.Client, author: dict[str, Any], reader: dict[str, Any], moderator: dict[str, Any]
) -> None:
    story = create_story(client, author["token"])
    chapter = create_chapter(client, author["token"], story["id"])

    created = request(
        client,
        "POST",
        "/api/v1/reports/error",
        token=reader["token"],
        json={
            "story_id": story["id"],
            "chapter_id": chapter["id"],
            "report_type": "typo",
            "description": "Missing word in paragraph two.",
        },
    )
    assert created.status_code == 201, created.text

    listed = request(client, "GET", "/api/v1/reports/error", token=moderator["token"])
    assert created.json()["id"] in {item["id"] for item in listed.json()}

    fixed = request(
        client,
        "PATCH",
        f"/api/v1/reports/error/{created.json()['id']}",
        token=moderator["token"],
        json={"status": "fixed"},
    )
    assert fixed.status_code == 200, fixed.text
    assert fixed.json()["status"] == "fixed"


def test_moderator_can_suspend_and_unban_a_user(
    client: httpx.Client, moderator: dict[str, Any]
) -> None:
    target = register(client, prefix="e2e_suspend")
    until = (datetime.now(UTC) + timedelta(days=1)).isoformat()

    suspended = request(
        client,
        "POST",
        f"/api/v1/admin/users/{target['id']}/suspend",
        token=moderator["token"],
        json={"reason": "Spamming comments.", "until": until},
    )
    assert suspended.status_code == 200, suspended.text
    assert suspended.json()["is_active"] is False or suspended.json()["suspended_until"]

    assert_error(login(client, target["email"], target["password"]), 401, "UNAUTHORIZED")

    unbanned = request(
        client, "POST", f"/api/v1/admin/users/{target['id']}/unban", token=moderator["token"]
    )
    assert unbanned.status_code == 200, unbanned.text
    assert login(client, target["email"], target["password"]).status_code == 200


def test_ban_blocks_login_and_privileged_access(
    client: httpx.Client, moderator: dict[str, Any]
) -> None:
    target = register(client, prefix="e2e_ban")
    banned = request(
        client,
        "POST",
        f"/api/v1/admin/users/{target['id']}/ban",
        token=moderator["token"],
        json={"reason": "Repeated policy violations."},
    )
    assert banned.status_code == 200, banned.text
    assert banned.json()["banned_at"] is not None

    assert_error(login(client, target["email"], target["password"]), 401, "UNAUTHORIZED")
    # The token issued before the ban still exists, but privileged routes verify the account.
    assert_error(
        request(client, "GET", "/api/v1/moderation/queue", token=target["token"]),
        403,
        "FORBIDDEN",
    )


def test_shadow_ban_toggles(client: httpx.Client, moderator: dict[str, Any]) -> None:
    target = register(client, prefix="e2e_shadow")
    for enabled in (True, False):
        response = request(
            client,
            "POST",
            f"/api/v1/admin/users/{target['id']}/shadow-ban",
            token=moderator["token"],
            json={"reason": "Testing the toggle.", "enabled": enabled},
        )
        assert response.status_code == 200, response.text
        assert response.json()["is_shadow_banned"] is enabled


def test_nobody_can_sanction_themselves_or_their_peers(
    client: httpx.Client, moderator: dict[str, Any], admin: dict[str, Any]
) -> None:
    payload = {"reason": "Not allowed."}
    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/admin/users/{moderator['id']}/ban",
            token=moderator["token"],
            json=payload,
        ),
        403,
        "FORBIDDEN",
    )
    # An admin is above a moderator, so a moderator cannot sanction an admin.
    assert_error(
        request(
            client,
            "POST",
            f"/api/v1/admin/users/{admin['id']}/ban",
            token=moderator["token"],
            json=payload,
        ),
        403,
        "FORBIDDEN",
    )


def test_sanctioning_a_missing_user_is_404(
    client: httpx.Client, moderator: dict[str, Any]
) -> None:
    assert_error(
        request(
            client,
            "POST",
            "/api/v1/admin/users/999999999/ban",
            token=moderator["token"],
            json={"reason": "Ghost."},
        ),
        404,
        "NOT_FOUND",
    )


# ── The triage filters and the report queue (ADR-112) ─────────────────────
#
# The three `/reports/*` list endpoints have always declared `ai_status`, `priority`,
# `assigned_to` and `sort`, and `list_reports` passed none of them to the query: every value
# answered the unfiltered list, ordered newest-first. The report branch of the queue had the
# mirror-image defect — it handed `ai_status` to the repository's **`status`** argument, so
# `ai_status=needs_human` asked for reports whose lifecycle status was literally `needs_human`
# and matched nothing.
#
# The case state lives in `moderation_cases` (one row per target), so these specs write it there
# and assert through the API: the join is the contract between the two tables.
#
# Two pieces of discipline the fixtures force:
#
# * every spec files its reports against its **own** chapter and scopes every assertion with
#   `?chapter_id=`, because the suite shares one database with earlier runs (the same trap the
#   browser suite documents) — an unqualified `== {id}` would also see yesterday's reports;
# * the six report routes share one `report` bucket (5/min), so the setup phase and the assertion
#   phase are separated by the same `ratelimit:*` sweep the autouse fixture performs per test.


def _reset_limiter(redis_client: redis.Redis) -> None:
    """Empty every rate-limit bucket, exactly as `clear_rate_limits` does between tests."""
    keys = list(redis_client.scan_iter("ratelimit:*"))
    if keys:
        redis_client.delete(*keys)


def _error_report(
    client: httpx.Client, reader: dict[str, Any], story_id: int, chapter_id: int, description: str
) -> int:
    """One error report: the kind whose target is a chapter, which is what scopes these specs."""
    created = request(
        client,
        "POST",
        "/api/v1/reports/error",
        token=reader["token"],
        json={
            "story_id": story_id,
            "chapter_id": chapter_id,
            "report_type": "typo",
            "description": description,
        },
    )
    assert created.status_code == 201, created.text
    return int(created.json()["id"])


def _set_case_state(report_id: int, **columns: Any) -> None:
    """Move a report's case row, the same columns a moderator action writes."""
    assignments = ", ".join(f"{name} = :{name}" for name in columns)
    with create_session() as session:
        session.execute(
            text(
                f"UPDATE moderation_cases SET {assignments} "
                "WHERE target_type = 'report' AND target_id = :id"
            ),
            {**columns, "id": report_id},
        )
        session.commit()


def _report_ids(
    client: httpx.Client, moderator: dict[str, Any], kind: str = "content", **params: Any
) -> list[int]:
    response = request(
        client, "GET", f"/api/v1/reports/{kind}", params=params, token=moderator["token"]
    )
    assert response.status_code == 200, response.text
    return [int(item["id"]) for item in response.json()]


def _a_chapter(client: httpx.Client, author: dict[str, Any]) -> tuple[int, int]:
    """A private story + chapter, so `?chapter_id=` narrows a list to this spec's reports."""
    story = create_story(client, author["token"], title=f"e2e_triage {unique()}")
    chapter = create_chapter(client, author["token"], story["id"])
    return int(story["id"]), int(chapter["id"])


def test_the_report_list_filters_by_case_state(
    client: httpx.Client,
    redis_client: redis.Redis,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """`ai_status` narrows to the case state — including the `auto_decided` summary tab."""
    story_id, chapter_id = _a_chapter(client, author)
    untouched = _error_report(client, reader, story_id, chapter_id, "Nobody looked at this.")
    needs_human = _error_report(client, reader, story_id, chapter_id, "The model was unsure.")
    approved = _error_report(client, reader, story_id, chapter_id, "The model approved it.")
    rejected = _error_report(client, reader, story_id, chapter_id, "The model rejected it.")

    _set_case_state(needs_human, ai_status="needs_human")
    _set_case_state(approved, ai_status="auto_approved")
    _set_case_state(rejected, ai_status="auto_rejected")

    scope = {"chapter_id": chapter_id}
    _reset_limiter(redis_client)
    assert set(_report_ids(client, moderator, "error", **scope)) == {
        untouched,
        needs_human,
        approved,
        rejected,
    }
    assert set(_report_ids(client, moderator, "error", ai_status="needs_human", **scope)) == {
        needs_human
    }
    assert set(_report_ids(client, moderator, "error", ai_status="unreviewed", **scope)) == {
        untouched
    }
    # One tab, two stored states — the same definition `QueueCountsDto.auto_decided` uses.
    assert set(_report_ids(client, moderator, "error", ai_status="auto_decided", **scope)) == {
        approved,
        rejected
    }


def test_the_report_list_filters_by_priority_and_assignee(
    client: httpx.Client,
    redis_client: redis.Redis,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """`priority` and `assigned_to` (`me`, `unassigned`, an id) reach the case row."""
    story_id, chapter_id = _a_chapter(client, author)
    urgent = _error_report(client, reader, story_id, chapter_id, "Take this one first.")
    mine = _error_report(client, reader, story_id, chapter_id, "I am looking at it.")
    rest = _error_report(client, reader, story_id, chapter_id, "Neither urgent nor assigned.")

    _set_case_state(urgent, priority="high")
    _set_case_state(mine, assigned_to_id=moderator["id"])

    scope = {"chapter_id": chapter_id}
    _reset_limiter(redis_client)
    assert set(_report_ids(client, moderator, "error", priority="high", **scope)) == {urgent}
    assert set(_report_ids(client, moderator, "error", assigned_to="me", **scope)) == {mine}
    assert set(
        _report_ids(client, moderator, "error", assigned_to=str(moderator["id"]), **scope)
    ) == {mine}
    assert set(_report_ids(client, moderator, "error", assigned_to="unassigned", **scope)) == {
        urgent,
        rest,
    }


def test_the_report_list_orders_by_the_documented_sort(
    client: httpx.Client,
    redis_client: redis.Redis,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """`sort=newest` (the default) and `sort=oldest` are opposite ends of the same list."""
    story_id, chapter_id = _a_chapter(client, author)
    first = _error_report(client, reader, story_id, chapter_id, "Filed first.")
    second = _error_report(client, reader, story_id, chapter_id, "Filed second.")
    third = _error_report(client, reader, story_id, chapter_id, "Filed third.")

    scope = {"chapter_id": chapter_id}
    _reset_limiter(redis_client)
    assert _report_ids(client, moderator, "error", **scope) == [third, second, first]
    assert _report_ids(client, moderator, "error", sort="oldest", **scope) == [first, second, third]
    # `priority` puts a high-priority case in front of a newer normal one.
    _set_case_state(first, priority="high")
    assert _report_ids(client, moderator, "error", sort="priority", **scope)[0] == first


def test_an_unknown_report_filter_is_refused(
    client: httpx.Client, moderator: dict[str, Any]
) -> None:
    """A closed vocabulary is checked: a typo must not answer "nothing to triage"."""
    for field, params in (
        ("ai_status", {"ai_status": "sideways"}),
        ("priority", {"priority": "urgent"}),
        ("sort", {"sort": "random"}),
        ("assigned_to", {"assigned_to": "whoever"}),
    ):
        refused = request(
            client, "GET", "/api/v1/reports/content", params=params, token=moderator["token"]
        )
        assert_error(refused, 422, "VALIDATION_ERROR")
        assert refused.json()["error"]["field"] == field, refused.text


def test_the_report_queue_filters_by_case_state(
    client: httpx.Client,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """The queue's report branch reads `ai_status` as a case state, not as a report status."""
    story_id, chapter_id = _a_chapter(client, author)
    waiting = _error_report(client, reader, story_id, chapter_id, "Waiting for a human.")
    resolved = _error_report(client, reader, story_id, chapter_id, "Already handled.")

    _set_case_state(waiting, ai_status="needs_human")
    _set_case_state(resolved, ai_status="human_resolved")

    response = request(
        client,
        "GET",
        "/api/v1/moderation/queue",
        token=moderator["token"],
        params={"target_type": "report", "ai_status": "needs_human", "sort": "newest"},
    )
    assert response.status_code == 200, response.text
    items = response.json()["items"] if isinstance(response.json(), dict) else response.json()
    ids = {int(item["id"]) for item in items}
    assert waiting in ids
    assert resolved not in ids


def test_the_queue_accepts_the_auto_decided_tab(
    client: httpx.Client,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """The contract declares `auto_decided`; the handler used to answer it with a 422."""
    story_id, chapter_id = _a_chapter(client, author)
    approved = _error_report(client, reader, story_id, chapter_id, "Approved by the model.")
    _set_case_state(approved, ai_status="auto_approved")

    response = request(
        client,
        "GET",
        "/api/v1/moderation/queue",
        token=moderator["token"],
        params={"target_type": "report", "ai_status": "auto_decided", "sort": "newest"},
    )
    assert response.status_code == 200, response.text
    items = response.json()["items"] if isinstance(response.json(), dict) else response.json()
    assert approved in {int(item["id"]) for item in items}


def test_the_report_queue_paginates_and_counts_as_one_inbox(
    client: httpx.Client,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """One page of one inbox: `limit` bounds the page and `total` counts every match.

    The three kinds used to be fetched in a loop with the same `skip`/`limit`, so a page could
    hold up to three times its size and `total` was the length of the page.
    """
    story_id, chapter_id = _a_chapter(client, author)
    mine = {
        _error_report(client, reader, story_id, chapter_id, f"Page fixture {index}.")
        for index in range(3)
    }

    def page(skip: int) -> dict[str, Any]:
        response = request(
            client,
            "GET",
            "/api/v1/moderation/queue",
            token=moderator["token"],
            params={
                "target_type": "report",
                "ai_status": "unreviewed",
                "include_counts": True,
                "sort": "newest",
                "limit": 1,
                "skip": skip,
            },
        )
        assert response.status_code == 200, response.text
        return response.json()

    first = page(0)
    assert len(first["items"]) == 1
    assert first["total"] >= 3
    second = page(1)
    assert len(second["items"]) == 1
    assert second["items"][0]["id"] != first["items"][0]["id"]
    # The page really is drawn from this spec's reports (newest first, so they lead the list).
    assert int(first["items"][0]["id"]) in mine


def test_error_reports_filter_by_chapter(
    client: httpx.Client,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """`?chapter_id=` narrows an error report to its polymorphic target (ADR-111 left it untested)."""
    story_id = create_story(client, author["token"], title=f"e2e_chapters {unique()}")["id"]
    first = create_chapter(client, author["token"], story_id)
    second = create_chapter(client, author["token"], story_id)

    report = {
        chapter_id: _error_report(client, reader, story_id, chapter_id, "Missing word.")
        for chapter_id in (first["id"], second["id"])
    }

    scoped_first = _report_ids(client, moderator, "error", chapter_id=first["id"])
    assert scoped_first == [report[first["id"]]]
    scoped_second = _report_ids(client, moderator, "error", chapter_id=second["id"])
    assert scoped_second == [report[second["id"]]]


# ── The total a report page needs to say "1–50 of N" (ADR-114) ────────────
#
# The body stays a plain list (`Vec<ReportDto>` in the frozen contract), so the count travels in
# `X-Total-Count` — the shape `/stories`, `/admin/users`, `/admin/outbox` and `/admin/taxonomy`
# already use. Without it a page can only guess: a full page has an unknowable next page, and a
# short one can still be the first of several.
#
# The specs scope themselves with `?chapter_id=` for the reason recorded in `reference/testing.md`:
# one database, previous runs, so an unqualified count is nobody's number.


def _scoped_page(
    client: httpx.Client, moderator: dict[str, Any], chapter_id: int, **params: Any
) -> httpx.Response:
    return request(
        client,
        "GET",
        "/api/v1/reports/error",
        params={"chapter_id": chapter_id, **params},
        token=moderator["token"],
    )


def test_a_report_page_reports_its_total_in_the_header(
    client: httpx.Client,
    redis_client: redis.Redis,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """`X-Total-Count` is the number of matches, not the number of rows on the page."""
    story_id, chapter_id = _a_chapter(client, author)
    for index in range(3):
        _error_report(client, reader, story_id, chapter_id, f"Header fixture {index}.")

    _reset_limiter(redis_client)
    page = _scoped_page(client, moderator, chapter_id)
    assert page.status_code == 200, page.text
    assert page.headers["x-total-count"].isdigit(), page.headers
    assert int(page.headers["x-total-count"]) == 3
    assert len(page.json()) == 3

    # A single-row page still reports all three: that is the whole point of the header.
    narrow = _scoped_page(client, moderator, chapter_id, limit=1)
    assert narrow.status_code == 200, narrow.text
    assert len(narrow.json()) == 1
    assert int(narrow.headers["x-total-count"]) == 3


def test_the_report_total_is_the_same_on_every_page(
    client: httpx.Client,
    redis_client: redis.Redis,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """Paging moves the rows, never the total — which is what makes a pager honest."""
    story_id, chapter_id = _a_chapter(client, author)
    ids = {
        _error_report(client, reader, story_id, chapter_id, f"Paging fixture {index}.")
        for index in range(3)
    }

    _reset_limiter(redis_client)
    first = _scoped_page(client, moderator, chapter_id, limit=1, skip=0)
    second = _scoped_page(client, moderator, chapter_id, limit=1, skip=1)
    assert first.status_code == 200 and second.status_code == 200, (first.text, second.text)

    assert first.headers["x-total-count"] == second.headers["x-total-count"] == "3"
    assert first.json()[0]["id"] != second.json()[0]["id"]
    assert {first.json()[0]["id"], second.json()[0]["id"]} <= ids


def test_the_report_total_follows_the_filters(
    client: httpx.Client,
    redis_client: redis.Redis,
    author: dict[str, Any],
    reader: dict[str, Any],
    moderator: dict[str, Any],
) -> None:
    """The count describes the filtered set: a tab's "of N" must match the rows it shows."""
    story_id, chapter_id = _a_chapter(client, author)
    _error_report(client, reader, story_id, chapter_id, "Nobody looked at this.")
    _error_report(client, reader, story_id, chapter_id, "Nor this one.")
    flagged = _error_report(client, reader, story_id, chapter_id, "The model was unsure.")
    _set_case_state(flagged, ai_status="needs_human")

    _reset_limiter(redis_client)
    everything = _scoped_page(client, moderator, chapter_id)
    assert int(everything.headers["x-total-count"]) == 3

    needs_human = _scoped_page(client, moderator, chapter_id, ai_status="needs_human")
    assert needs_human.status_code == 200, needs_human.text
    assert int(needs_human.headers["x-total-count"]) == 1
    assert [item["id"] for item in needs_human.json()] == [flagged]



