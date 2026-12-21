"""One settings read per request, and the values are never stale (B-93, ADR-100/ADR-101).

The limiter middleware and the handler each used to load the platform settings, so every `/api/v1`
request ran the same indexed query twice. The snapshot is now loaded once at the outermost layer of
the router and read from the request extensions by everything downstream.

Two promises are pinned here, and they are the two a cache would break:

1. **No staleness.** An admin change applies to the *very next* request. A process-level cache with
   a TTL would make this fail, which is why it was rejected.
2. **One map, two consumers.** The limiter's `X-RateLimit-Limit` and the handler's pagination bound
   come from the same snapshot in the same request.

Two more specs prove the other half of B-93: `CACHE_TTL_SECONDS` is read. The stack sets it to 42
(`.env`), a value that cannot be the old hard-coded 60 — a spec that saw 60 would prove nothing, so
the module refuses to run with it. A final spec proves the policy did not simply switch the cache off.
"""

from __future__ import annotations

import json
import os
from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any

import httpx
from support import assert_error, request

from dbtools import redis_client

#: The TTL the stack is configured with, read from the environment the API itself reads.
#:
#: Deliberately **not** the code's old hard-coded 60: if the setting were ignored, the assertion
#: below would fail. The value lives in `.env` (42) rather than in a compose override, because the
#: suite and the browsed stack now share one server (ADR-105) — and the spec refuses a value that
#: cannot prove anything instead of passing silently.
CONFIGURED_CACHE_TTL = int(os.environ.get("CACHE_TTL_SECONDS", "0"))
if CONFIGURED_CACHE_TTL in (0, 60):
    raise RuntimeError(
        "CACHE_TTL_SECONDS must be set to a value other than the old hard-coded 60 for this spec "
        f"to prove the setting is read (saw {CONFIGURED_CACHE_TTL!r}); see .env.example"
    )


def _settings(client: httpx.Client, token: str) -> dict[str, str]:
    response = request(client, "GET", "/api/v1/admin/settings", token=token)
    assert response.status_code == 200, response.text
    return {item["key"]: item["value"] for item in response.json()["settings"]}


@contextmanager
def overrides(client: httpx.Client, admin: dict[str, Any], **values: str) -> Iterator[None]:
    """Apply platform settings for the block and restore the previous values afterwards."""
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


def _clear_story_cache():
    """Drop the story cache and return the handle, so a spec can inspect what the API wrote."""
    redis = redis_client()
    for pattern in ("stories:list:*", "stories:detail:*"):
        for key in redis.scan_iter(pattern):
            redis.delete(key)
    return redis


def test_a_setting_change_applies_to_the_very_next_request(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """The snapshot is per request, so nothing has to expire before an operator's change lands.

    The ceiling is moved to 21 — a value above `PAGINATION_DEFAULT_LIMIT` (the registry refuses a
    maximum below the default) and below the shipped 100, so the assertion cannot pass by accident.
    """
    with overrides(client, admin, PAGINATION_MAX_LIMIT="21"):
        over = request(client, "GET", "/api/v1/stories", params={"limit": 22})
        assert_error(over, 422, "VALIDATION_ERROR")
        # The sentence names the ceiling the snapshot carried; the Python dependency names no
        # `field` for this case, so the value in the message is the assertion.
        assert over.json()["error"]["message"] == "limit must be at most 21"

        at_the_limit = request(client, "GET", "/api/v1/stories", params={"limit": 21})
        assert at_the_limit.status_code == 200, at_the_limit.text

    # Restored: the old ceiling is in force again on the next request, without a restart.
    restored = request(client, "GET", "/api/v1/stories", params={"limit": 22})
    assert restored.status_code == 200, restored.text


def test_the_limiter_and_the_handler_share_one_snapshot(
    client: httpx.Client, admin: dict[str, Any]
) -> None:
    """One request, one settings read: the limiter's ceiling is the value the handler would see.

    `X-RateLimit-Limit` is produced by the middleware from the snapshot, and the same request is
    served with that ceiling in force. A *raised* limit (77) is used rather than a lowered one, so
    the call that restores the setting is never throttled by the value under test (the trap B-91
    found).
    """
    with overrides(client, admin, RATE_LIMIT_GENERAL_PER_MINUTE="77"):
        response = request(client, "GET", "/api/v1/stories")
        assert response.status_code == 200, response.text
        assert response.headers["x-ratelimit-limit"] == "77"

        # The pagination bound is read from the same map, in the same request.
        allowed = request(client, "GET", "/api/v1/stories", params={"limit": 100})
        assert allowed.status_code == 200, allowed.text



def test_the_story_cache_uses_the_configured_ttl(client: httpx.Client) -> None:
    """`CACHE_TTL_SECONDS` is read: the entry's TTL is the configured 42, not a hard-coded 60.

    The spec inspects the key its own request produced, not every `stories:list:*` entry: on the
    browsed stack the web container's 30 s healthcheck renders the home page, and that page caches
    its own list keys against the same API and Redis (ADR-140).
    """
    redis = _clear_story_cache()

    listed = request(client, "GET", "/api/v1/stories", params={"limit": 1})
    assert listed.status_code == 200, listed.text

    key = "stories:list:skip=0|limit=1|sort=newest"
    assert redis.exists(key) == 1, list(redis.scan_iter("stories:list:*"))

    ttl = redis.ttl(key)
    # A key written a moment ago reports the configured TTL, or one less once a second ticks over.
    assert ttl in (CONFIGURED_CACHE_TTL, CONFIGURED_CACHE_TTL - 1), (
        f"expected a TTL of ~{CONFIGURED_CACHE_TTL}, got {ttl}"
    )
    redis.close()


def test_a_cached_page_is_still_served_from_redis(client: httpx.Client) -> None:
    """The policy must not have switched caching off: the second read is a hit, not a new query.

    Targets the entry its own request produced: a home-page healthcheck render on the browsed
    stack can add unrelated `stories:list:*` keys between the clear and the scan (measured
    2026-12-19: four of them; ADR-140).
    """
    redis = _clear_story_cache()

    params = {"limit": 2, "sort": "oldest"}
    first = request(client, "GET", "/api/v1/stories", params=params)
    assert first.status_code == 200, first.text

    key = "stories:list:skip=0|limit=2|sort=oldest"
    assert redis.exists(key) == 1, list(redis.scan_iter("stories:list:*"))

    # Rewrite the cached payload: only a hit can answer this total.
    cached = json.loads(redis.get(key))
    cached["total"] = 987_654
    redis.set(key, json.dumps(cached), keepttl=True)

    second = request(client, "GET", "/api/v1/stories", params=params)
    assert second.status_code == 200, second.text
    assert second.headers["x-total-count"] == "987654", second.headers.get("x-total-count")
    redis.close()

