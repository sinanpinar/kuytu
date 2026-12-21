"""Load probe: the Faz 0 baseline, and the P0 reproductions.

This is **not** a pytest module. It runs inside the suite's own image, on the compose network,
against a running stack::

    docker compose --profile test run --rm --no-deps --entrypoint python api-tests \\
        /tests/perf_probe.py measure --paths /api/v1/stories --concurrency 50 --duration 30

Three subcommands, because the baseline needs all three and they must share one client:

``seed``     create published stories so a measurement has something to measure. The isolated
             stack starts empty (schema + reference rows only), so an unseeded run measures a
             table with a handful of rows and says nothing about the catalogue.

``measure``  fire GETs at a fixed concurrency for a fixed duration and report p50/p95/p99, the
             achieved request rate and the status histogram. Two layers, on purpose:

             * ``--rate-limit off`` measures **capacity** — the API's real ceiling, which is
               ``DB_MAX_CONNECTIONS`` (10 by default) against MySQL, not the limiter.
             * ``--rate-limit on`` measures the **user-visible ceiling**, which is
               ``RATE_LIMIT_GENERAL_PER_MINUTE`` (60/min per ``ip:path``) and nothing else.
               A capacity number taken with the limiter on is a measurement of the limiter.
             * ``--rate-limit keep`` leaves the row alone: two processes flipping it race, and the
               loser can restore ``false`` (measured 2026-11-25). Use this for parallel runs.

             **This client is the bottleneck above ~250 rps.** It is one Python process on one
             asyncio loop: at concurrency 50 it reaches ~230-250 rps while the API container sits at
             ~2.8 % CPU. Four processes in parallel reach ~750 rps at p50 45 ms, which proves the
             server was idle — so a single-process number is a *relative* comparison, never the
             API's capacity. For an absolute ceiling use a real load generator (``oha``/``hey``).

``paywall``  the P0-1 reproduction: a paid chapter's body must not appear in the chapter list.

``RATE_LIMIT_ENABLED`` is a row in ``settings`` (``service='app'``), not an environment value, so
turning it off is an admin API call and the previous value is restored afterwards — a probe must
not leave a stack's limiter disabled.
"""

from __future__ import annotations

import argparse
import asyncio
import json
import os
import statistics
import sys
import time
from typing import Any

import httpx

API_BASE_URL = os.environ["API_BASE_URL"]
ADMIN_EMAIL = os.environ["E2E_ADMIN_EMAIL"]
ADMIN_PASSWORD = os.environ["E2E_ADMIN_PASSWORD"]
PASSWORD = os.environ["E2E_PASSWORD"]
EMAIL_DOMAIN = os.environ["E2E_EMAIL_DOMAIN"]

#: A paid chapter price high enough to be unmistakable in a fixture, low enough to stay in range.
PAID_PRICE_COINS = 50


# ── HTTP helpers ───────────────────────────────────────────────────────────────


def _unique(prefix: str) -> str:
    """A short, unique, username-safe token for e-mails, usernames and titles."""
    return f"{prefix}_{int(time.time() * 1000) % 10_000_000}_{os.getpid() % 1000}"


def login(client: httpx.Client, identifier: str, password: str) -> dict[str, Any]:
    """Log in and return ``{token, refresh_token, user}``, failing loudly.

    The API answers ``access_token``; this normalises it to ``token`` so the call sites read the
    same in this file as they do in the pytest suite's ``support.login_tokens``.
    """
    response = client.post(
        "/api/v1/auth/login", json={"identifier": identifier, "password": password}
    )
    response.raise_for_status()
    body = response.json()
    return {
        "token": body["access_token"],
        "refresh_token": body.get("refresh_token"),
        "user": body.get("user"),
    }


def register(client: httpx.Client, prefix: str = "perf") -> dict[str, Any]:
    """Two-step registration, finishing with the code the development stack echoes back."""
    handle = _unique(prefix)
    pending = client.post(
        "/api/v1/auth/register",
        json={
            "username": handle,
            "email": f"{handle}@{EMAIL_DOMAIN}",
            "password": PASSWORD,
            "accept_terms": True,
            "display_name": handle,
        },
    )
    pending.raise_for_status()
    body = pending.json()
    confirmed = client.post(
        "/api/v1/auth/register/confirm",
        json={"registration_id": body["registration_id"], "code": body["verification_code"]},
    )
    confirmed.raise_for_status()
    tokens = confirmed.json()
    return {
        "id": tokens["user"]["id"],
        "email": f"{handle}@{EMAIL_DOMAIN}",
        "password": PASSWORD,
        "token": tokens["access_token"],
    }


def bearer(token: str) -> dict[str, str]:
    """The authorization header for one bearer token."""
    return {"Authorization": f"Bearer {token}"}


# ── subcommand: seed ───────────────────────────────────────────────────────────


def seed(stories: int, chapters: int) -> dict[str, Any]:
    """Create ``stories`` published stories, each with ``chapters`` chapters.

    The first chapter of every story is free and the second is paid: the paid one is what the
    ``paywall`` reproduction reads, and the mix is what the reader route renders. A locked chapter
    is never fetched for its body, so it costs the API nothing in a steady state.
    """
    with httpx.Client(base_url=API_BASE_URL, timeout=30.0) as client:
        admin = login(client, ADMIN_EMAIL, ADMIN_PASSWORD)
        # Seeding issues hundreds of writes on the same paths, so the general limiter (60/min per
        # ``ip:path``) would answer 429 halfway through and leave a half-built catalogue behind.
        # It is switched off for the duration and restored in the ``finally`` block.
        previous_rate_limit = _set_rate_limit(False)
        author = register(client, "perf_author")
        created: list[dict[str, int]] = []
        started = time.perf_counter()

        try:
            for index in range(stories):
                story = client.post(
                    "/api/v1/stories",
                    headers=bearer(author["token"]),
                    json={
                        "title": f"Perf story {_unique('s')}",
                        "description": (
                            "A seeded story used to measure the catalogue under load. It carries "
                            "enough text for the fulltext index to have something to match."
                        ),
                    },
                )
                story.raise_for_status()
                story_id = story.json()["id"]

                chapter_ids: list[int] = []
                for position in range(1, chapters + 1):
                    paid = position == 2
                    chapter = client.post(
                        f"/api/v1/stories/{story_id}/chapters",
                        headers=bearer(author["token"]),
                        json={
                            "title": f"Chapter {position}",
                            "content": (
                                f"Chapter {position} of a seeded story. "
                                + "The wife and her husband talk about the evening. " * 30
                            ),
                            "is_free": not paid,
                            "price_coins": PAID_PRICE_COINS if paid else 0,
                        },
                    )
                    chapter.raise_for_status()
                    chapter_ids.append(chapter.json()["id"])

                client.post(
                    f"/api/v1/stories/{story_id}/submit", headers=bearer(author["token"])
                ).raise_for_status()
                client.post(
                    f"/api/v1/moderation/queue/{story_id}/approve",
                    headers=bearer(admin["token"]),
                ).raise_for_status()
                created.append(
                    {
                        "story_id": story_id,
                        "first_chapter": chapter_ids[0],
                        "paid_chapter": chapter_ids[1] if len(chapter_ids) > 1 else 0,
                    }
                )
                if (index + 1) % 10 == 0:
                    print(f"  seeded {index + 1}/{stories}", flush=True)
        finally:
            _set_rate_limit(previous_rate_limit)
            print(f"  rate limiter restored (was {previous_rate_limit})", flush=True)

        summary = {
            "stories": len(created),
            "chapters_per_story": chapters,
            "elapsed_seconds": round(time.perf_counter() - started, 2),
            "sample": created[:3],
        }
        print(json.dumps(summary, indent=2))
        return summary


# ── subcommand: measure ────────────────────────────────────────────────────────


def _percentile(sorted_values: list[float], fraction: float) -> float:
    """Nearest-rank percentile; an empty sample answers 0."""
    if not sorted_values:
        return 0.0
    index = min(len(sorted_values) - 1, max(0, int(round(fraction * (len(sorted_values) - 1)))))
    return sorted_values[index]


async def _measure_one(
    client: httpx.AsyncClient,
    url: str,
    latencies: list[float],
    statuses: dict[int, int],
) -> None:
    """One request: record its latency in milliseconds and its status."""
    started = time.perf_counter()
    try:
        response = await client.get(url)
        status = response.status_code
    except httpx.HTTPError:
        status = 0  # transport failure, counted apart from an HTTP error
    latencies.append((time.perf_counter() - started) * 1000.0)
    statuses[status] = statuses.get(status, 0) + 1


async def _run_path(url: str, concurrency: int, duration: float) -> dict[str, Any]:
    """Hammer one URL for ``duration`` seconds at ``concurrency`` parallel requests.

    The semaphore is what fixes the concurrency: each worker loop issues one request at a time, so
    exactly ``concurrency`` requests are in flight. Without it the loop count would be the load and
    a slow response would silently reduce the pressure — which is the opposite of a measurement.
    """
    limits = httpx.Limits(max_connections=concurrency, max_keepalive_connections=concurrency)
    semaphore = asyncio.Semaphore(concurrency)
    latencies: list[float] = []
    statuses: dict[int, int] = {}
    deadline = time.perf_counter() + duration

    async with httpx.AsyncClient(base_url=API_BASE_URL, timeout=60.0, limits=limits) as client:
        # Warm the pool first: the first request of a worker pays DNS + TCP + TLS.
        await client.get(url)

        async def worker() -> None:
            while time.perf_counter() < deadline:
                async with semaphore:
                    await _measure_one(client, url, latencies, statuses)

        await asyncio.gather(*[worker() for _ in range(concurrency)])

    latencies.sort()
    total = len(latencies)
    return {
        "path": url,
        "requests": total,
        "rps": round(total / duration, 1) if duration > 0 else 0.0,
        "p50_ms": round(_percentile(latencies, 0.50), 1),
        "p95_ms": round(_percentile(latencies, 0.95), 1),
        "p99_ms": round(_percentile(latencies, 0.99), 1),
        "max_ms": round(latencies[-1], 1) if latencies else 0.0,
        "mean_ms": round(statistics.fmean(latencies), 1) if latencies else 0.0,
        "statuses": {str(code): count for code, count in sorted(statuses.items())},
    }


def _set_rate_limit(enabled: bool) -> bool:
    """Flip ``RATE_LIMIT_ENABLED`` through the admin API and return the previous value.

    The contract is not a flat map: ``GET /admin/settings`` answers ``{"settings": [entry, …]}``
    where an entry carries ``key`` and ``value``, and ``PUT`` takes ``{"values": {key: value}}``.
    Getting this wrong silently measures the limiter instead of the API, so it is spelled out.
    """
    with httpx.Client(base_url=API_BASE_URL, timeout=15.0) as client:
        admin = login(client, ADMIN_EMAIL, ADMIN_PASSWORD)
        token = bearer(admin["token"])
        current = client.get("/api/v1/admin/settings", headers=token)
        current.raise_for_status()
        entries = current.json()["settings"]
        row = next(entry for entry in entries if entry["key"] == "RATE_LIMIT_ENABLED")
        previous = str(row.get("value") or row.get("default") or "true").lower() == "true"

        updated = client.put(
            "/api/v1/admin/settings",
            headers=token,
            json={"values": {"RATE_LIMIT_ENABLED": "true" if enabled else "false"}},
        )
        updated.raise_for_status()
        applied = next(
            entry for entry in updated.json()["settings"] if entry["key"] == "RATE_LIMIT_ENABLED"
        )
        if str(applied.get("value")).lower() != ("true" if enabled else "false"):
            raise RuntimeError(f"RATE_LIMIT_ENABLED did not take: {applied}")
        return previous


def measure(
    paths: list[str], concurrency: int, duration: float, rate_limit: str
) -> dict[str, Any]:
    """Measure every path, restoring the limiter afterwards.

    ``rate_limit`` is ``"on"``, ``"off"`` or ``"keep"``. ``"keep"`` exists because two probe
    processes flipping the same row race each other: each reads the value, writes its own and then
    "restores" what it read — which can leave the stack's limiter **off** (measured 2026-11-25).
    Parallel runs must use ``"keep"`` and set the row once, outside the measurement.
    """
    previous = _set_rate_limit(rate_limit == "on") if rate_limit != "keep" else None
    results: list[dict[str, Any]] = []
    try:
        for path in paths:
            print(f"  measuring {path} (concurrency={concurrency}, {duration}s)", flush=True)
            results.append(asyncio.run(_run_path(path, concurrency, duration)))
    finally:
        if previous is not None:
            _set_rate_limit(previous)
            print(f"  rate limiter restored to its previous value ({previous})", flush=True)

    summary = {
        "api_base_url": API_BASE_URL,
        "concurrency": concurrency,
        "duration_seconds": duration,
        "rate_limit": rate_limit,
        "results": results,
    }
    print(json.dumps(summary, indent=2))
    return summary


# ── subcommand: paywall ────────────────────────────────────────────────────────


def paywall(story_id: int | None) -> dict[str, Any]:
    """P0-1: does the chapter list leak the body of a paid chapter?

    The single-chapter endpoint is the contract that works (402 ``CHAPTER_LOCKED``); the list is
    the path under suspicion. ``paid_rows_with_body > 0`` means an anonymous reader can read paid
    text without buying it.
    """
    with httpx.Client(base_url=API_BASE_URL, timeout=15.0) as client:
        author = register(client, "perf_paywall")
        if story_id is None:
            story = client.post(
                "/api/v1/stories",
                headers=bearer(author["token"]),
                json={"title": f"Paywall probe {_unique('p')}", "description": "probe"},
            )
            story.raise_for_status()
            story_id = story.json()["id"]
            paid = client.post(
                f"/api/v1/stories/{story_id}/chapters",
                headers=bearer(author["token"]),
                json={
                    "title": "Paid chapter",
                    "content": "PAID-BODY-MARKER the text a reader must buy.",
                    "is_free": False,
                    "price_coins": PAID_PRICE_COINS,
                },
            )
            paid.raise_for_status()
            chapter_id = paid.json()["id"]
            client.post(
                f"/api/v1/stories/{story_id}/submit", headers=bearer(author["token"])
            ).raise_for_status()
            admin = login(client, ADMIN_EMAIL, ADMIN_PASSWORD)
            client.post(
                f"/api/v1/moderation/queue/{story_id}/approve", headers=bearer(admin["token"])
            ).raise_for_status()
        else:
            listing = client.get(f"/api/v1/stories/{story_id}/chapters").json()
            chapter_id = next(row["id"] for row in listing if not row["is_free"])

        # Anonymous, exactly like a crawler or a logged-out reader.
        single = client.get(f"/api/v1/stories/{story_id}/chapters/{chapter_id}")
        listing = client.get(f"/api/v1/stories/{story_id}/chapters")
        listing.raise_for_status()
        rows = listing.json()
        paid_rows = [row for row in rows if not row["is_free"]]
        leaked = [row["id"] for row in paid_rows if row.get("content")]

        summary = {
            "story_id": story_id,
            "paid_chapter_id": chapter_id,
            "single_chapter_status": single.status_code,
            "list_status": listing.status_code,
            "paid_rows_in_list": len(paid_rows),
            "paid_rows_with_body": len(leaked),
            "leaked_chapter_ids": leaked,
            "expected": "single_chapter_status=402 and paid_rows_with_body=0",
            "ok": single.status_code == 402 and not leaked,
        }
        print(json.dumps(summary, indent=2))
        return summary


# ── entry point ────────────────────────────────────────────────────────────────


def main(argv: list[str]) -> int:
    """Parse the subcommand and dispatch it."""
    parser = argparse.ArgumentParser(description="Kuytu load probe (Faz 0 baseline)")
    sub = parser.add_subparsers(dest="command", required=True)

    seed_cmd = sub.add_parser("seed", help="create published fixtures")
    seed_cmd.add_argument("--stories", type=int, default=60)
    seed_cmd.add_argument("--chapters", type=int, default=3)

    measure_cmd = sub.add_parser("measure", help="run the load measurement")
    measure_cmd.add_argument(
        "--paths",
        default="/api/v1/stories,/api/v1/stories/1/chapters,/api/v1/search/stories?q=wife",
        help="comma-separated paths",
    )
    measure_cmd.add_argument("--concurrency", type=int, default=50)
    measure_cmd.add_argument("--duration", type=float, default=30.0)
    measure_cmd.add_argument("--rate-limit", choices=["on", "off", "keep"], default="off")
    measure_cmd.add_argument("--json-out", default="")

    paywall_cmd = sub.add_parser("paywall", help="P0-1 reproduction")
    paywall_cmd.add_argument("--story-id", type=int, default=None)

    args = parser.parse_args(argv)

    if args.command == "seed":
        seed(args.stories, args.chapters)
    elif args.command == "measure":
        summary = measure(
            [path.strip() for path in args.paths.split(",") if path.strip()],
            args.concurrency,
            args.duration,
            args.rate_limit,
        )
        if args.json_out:
            try:
                with open(args.json_out, "w", encoding="utf-8") as handle:
                    json.dump(summary, handle, indent=2)
            except OSError as error:
                # ``/tests`` is mounted read-only inside the suite's image; a failed write must not
                # hide a measurement that already ran.
                print(f"  could not write {args.json_out}: {error}", file=sys.stderr)
    else:
        paywall(args.story_id)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
