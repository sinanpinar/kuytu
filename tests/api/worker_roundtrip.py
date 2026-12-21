"""The AI timeout sweep, end to end: prepare → `kuytu-worker --once ai_job_timeout` → verify.

Why this is not a pytest spec: the sweep has no HTTP endpoint and the test image carries no
worker binary, so the only honest way to exercise it is to run the real binary between two HTTP
phases. `scripts/run-tests.sh` does exactly that on every API run (ADR-074).

    python /tests/worker_roundtrip.py prepare            # → JSON state on stdout
    docker compose … run --rm worker --once ai_job_timeout
    python /tests/worker_roundtrip.py verify '<state>'   # → "ok <job>"

The state is the token and the numbers a later phase cannot re-derive (the user's balance before
the charge, the price the job was priced at). It travels on stdout → shell variable → argv, so the
script never writes a file and the read-only `/tests` mount is irrelevant.
"""

from __future__ import annotations

import json
import os
import sys
import uuid
from typing import Any

import httpx
from sqlalchemy import text

import dbtools
from support import register, request

API_URL = os.environ.get("API_BASE_URL") or os.environ.get("API_INTERNAL_URL", "http://api:8000")
ADMIN_EMAIL = os.environ["E2E_ADMIN_EMAIL"]
ADMIN_PASSWORD = os.environ["E2E_ADMIN_PASSWORD"]


def _admin_token(client: httpx.Client) -> str:
    response = request(
        client, "POST", "/api/v1/auth/login", json={"email": ADMIN_EMAIL, "password": ADMIN_PASSWORD}
    )
    if response.status_code != 200:
        raise SystemExit(f"admin login failed: {response.status_code} {response.text}")
    return response.json()["access_token"]


def prepare() -> dict[str, Any]:
    """Charge a real wallet, then age the job past its deadline."""
    with httpx.Client(base_url=API_URL, timeout=30.0) as client:
        admin = _admin_token(client)
        user = register(client, prefix="e2e_ai_timeout")

        funded = request(
            client,
            "POST",
            f"/api/v1/admin/wallets/{user['id']}/adjust",
            token=admin,
            json={"amount": 200, "reason": "AI timeout round trip"},
        )
        if funded.status_code != 200:
            raise SystemExit(f"funding failed: {funded.status_code} {funded.text}")

        config = request(client, "GET", "/api/v1/ai-stories/config", token=user["token"]).json()
        unit = next(
            price["coins_per_chapter"] for price in config["prices"] if price["word_count"] == 500
        )
        created = request(
            client,
            "POST",
            "/api/v1/ai-stories/jobs",
            token=user["token"],
            json={
                "idempotency_key": str(uuid.uuid4()),
                "topic": "A story that will outlive its deadline.",
                "chapter_count": 2,
                "words_per_chapter": 500,
                "category_ids": [],
                "tag_ids": [],
            },
        )
        if created.status_code != 202:
            raise SystemExit(f"create failed: {created.status_code} {created.text}")
        job = created.json()

    # Age the row past the sweep's cutoff. The sweep reads `created_at`, and waiting out
    # `job_timeout_minutes` for real is not a test.
    minutes = int(config["settings"]["job_timeout_minutes"])
    session = dbtools.create_session()
    try:
        session.execute(
            text(
                "UPDATE ai_story_jobs SET created_at = DATE_SUB(UTC_TIMESTAMP(), INTERVAL :m MINUTE)"
                " WHERE id = :id"
            ),
            {"m": minutes + 1, "id": job["id"]},
        )
        session.commit()
    finally:
        session.close()

    return {
        "job_id": job["id"],
        "token": user["token"],
        "coin_cost": job["coin_cost"],
        "balance_before_charge": 200,
        "minutes": minutes,
    }


def verify(state: dict[str, Any]) -> None:
    with httpx.Client(base_url=API_URL, timeout=30.0) as client:
        token = state["token"]
        job = request(client, "GET", f"/api/v1/ai-stories/jobs/{state['job_id']}", token=token)
        if job.status_code != 200:
            raise SystemExit(f"job read failed: {job.status_code} {job.text}")
        body = job.json()

        # Nothing was delivered, so the whole charge comes back and the job is closed as
        # `expired` — the sweep's own status, distinct from a provider `failure`.
        problems = [
            f"{name}: expected {expected!r}, got {body.get(name)!r}"
            for name, expected in (
                ("status", "expired"),
                ("generated_chapters", 0),
                ("refund_coins", state["coin_cost"]),
                ("story_id", None),
            )
            if body.get(name) != expected
        ]
        if problems:
            raise SystemExit("; ".join(problems))
        if "timed out" not in (body.get("error_detail") or "").lower():
            raise SystemExit(f"the sweep did not record a timeout: {body.get('error_detail')!r}")

        wallet = request(client, "GET", "/api/v1/wallet", token=token).json()
        if wallet["balance"] != state["balance_before_charge"]:
            raise SystemExit(
                f"balance: expected {state['balance_before_charge']}, got {wallet['balance']}"
            )

        # The caller runs the sweep twice: a settled job must not be swept (or refunded) again,
        # so `refund_coins == coin_cost` and an unchanged balance prove the second run was a no-op.
        again = request(client, "GET", f"/api/v1/ai-stories/jobs/{state['job_id']}", token=token)
        if again.json()["refund_coins"] != state["coin_cost"]:
            raise SystemExit(f"a second sweep refunded twice: {again.json()['refund_coins']}")

    print(f"ok {state['job_id']}")


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        raise SystemExit("usage: worker_roundtrip.py prepare | verify <state-json>")
    if argv[1] == "prepare":
        print(json.dumps(prepare()))
        return 0
    if argv[1] == "verify":
        verify(json.loads(argv[2]))
        return 0
    raise SystemExit(f"unknown phase: {argv[1]}")


if __name__ == "__main__":
    sys.exit(main(sys.argv))
