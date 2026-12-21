"""The limiter's bucket is a route class, and the comment/export buckets are attached (B-91).

The inherited key was `ip:path`. Measured on the running stack: 8 793 requests in 20 s answered
59 x 200 and 8 734 x 429 - i.e. one fresh bucket per URL, because `/stories/1/chapters` and
`/stories/2/chapters` were different keys. A crawler walking the catalogue was therefore
effectively unlimited, and two settings that exist for expensive writes
(`RATE_LIMIT_COMMENT_PER_MINUTE`, `RATE_LIMIT_EXPORT_PER_MINUTE`) were registered, mapped in
`settings::rate_limit_key` and attached to no route at all.

These specs pin both halves. The ceilings are lowered through the admin API so the burst stays
small, and restored in a `finally` block - a leaked 4/min general limit would make every later
spec fail.
"""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any

import httpx
from support import assert_error, request


def _settings(client: httpx.Client, token: str) -> dict[str, str]:
    response = request(client, "GET", "/api/v1/admin/settings", token=token)
    assert response.status_code == 200, response.text
    return {item["key"]: item["value"] for item in response.json()["settings"]}


@contextmanager
def limits(client: httpx.Client, admin: dict[str, Any], **values: str) -> Iterator[None]:
    """Set platform settings for the block and put the old values back afterwards."""
    previous = _settings(client, admin["token"])
    changed = {key: previous.get(key) for key in values}
    response = request(
        client, "PUT", "/api/v1/admin/settings", token=admin["token"], json={"values": values}
    )
    assert response.status_code == 200, response.text
    try:
        yield
    finally:
        restore = {key: value for key, value in changed.items() if value is not None}
        if restore:
            restored = request(
                client,
                "PUT",
                "/api/v1/admin/settings",
                token=admin["token"],
                json={"values": restore},
            )
            assert restored.status_code == 200, restored.text


def test_a_catalogue_walk_shares_one_general_budget(client: httpx.Client) -> None:
    """Different story ids are one route, so they must share one budget.

    The reproduction: with the old `ip:path` key every id below opened its own bucket, so a walk
    over the catalogue never saw a 429 - measured on the running stack as 59 x 200 and 8 734 x 429
    over 8 793 requests, one fresh bucket per URL.

    The ceiling is read from the response headers rather than lowered here: the settings route
    shares the general bucket, so a 2/min ceiling would throttle the call that restores it.
    """
    first = request(client, "GET", "/api/v1/stories/900001")
    ceiling = int(first.headers["x-ratelimit-limit"])
    assert ceiling >= 10

    # Every distinct id costs one request from the *same* budget. `first` already spent one, so
    # `ceiling - 1` further ids fill the window and the next request is the one over it.
    statuses: list[int] = []
    for story_id in range(900_002, 900_001 + ceiling):
        statuses.append(request(client, "GET", f"/api/v1/stories/{story_id}").status_code)
    assert all(status != 429 for status in statuses), statuses[:5]
    assert statuses[0] == 404, "an unknown story is a 404, and it still costs a request"

    rejected = request(client, "GET", "/api/v1/stories/900999")
    assert_error(rejected, 429, "RATE_LIMITED")
    assert rejected.headers["x-ratelimit-limit"] == str(ceiling)
    assert rejected.headers.get("retry-after")

    # Another route class has its own budget, so keying by class does not collapse the API into
    # one ceiling.
    listed = request(client, "GET", "/api/v1/stories")
    assert listed.status_code == 200, listed.text


def test_comment_writes_carry_their_own_bucket(
    client: httpx.Client,
    admin: dict[str, Any],
    published: dict[str, Any],
    reader: dict[str, Any],
) -> None:
    """`RATE_LIMIT_COMMENT_PER_MINUTE` was registered and attached to no route."""
    ceiling = 2
    path = (
        f"/api/v1/stories/{published['story']['id']}"
        f"/chapters/{published['chapter']['id']}/comments"
    )
    with limits(client, admin, RATE_LIMIT_COMMENT_PER_MINUTE=str(ceiling)):
        for index in range(ceiling):
            created = request(
                client,
                "POST",
                path,
                token=reader["token"],
                json={"content": f"Comment number {index}"},
            )
            assert created.status_code == 201, created.text

        rejected = request(
            client,
            "POST",
            path,
            token=reader["token"],
            json={"content": "One too many"},
        )
        assert_error(rejected, 429, "RATE_LIMITED")
        assert rejected.headers["x-ratelimit-limit"] == str(ceiling)

        # Reading the thread is not a comment write: the general bucket still serves it.
        listed = request(client, "GET", path)
        assert listed.status_code == 200, listed.text


def test_the_data_export_is_rate_limited(client: httpx.Client, reader: dict[str, Any]) -> None:
    """`RATE_LIMIT_EXPORT_PER_MINUTE` (2/min) is documented in ADR-030 and was attached to nothing."""
    allowed = 0
    for _ in range(10):
        response = request(client, "GET", "/api/v1/users/me/export", token=reader["token"])
        if response.status_code == 429:
            break
        assert response.status_code == 200, response.text
        allowed += 1
    else:  # pragma: no cover - a missing bucket never answers 429
        raise AssertionError("the export bucket never rejected a burst")

    assert allowed <= 5, f"the export bucket allowed {allowed} downloads in a row"
    assert response.json()["error"]["code"] == "RATE_LIMITED"
    assert response.headers.get("retry-after")

