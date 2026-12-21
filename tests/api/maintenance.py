"""Put a **shared** stack back to a known state around a suite run (ADR-105).

The suites write to the stack somebody is also browsing, so two kinds of residue matter:

- **Settings the browser setup raises.** `tests/e2e/global-setup.ts` writes
  `RATE_LIMIT_GENERAL_PER_MINUTE` and `EMAIL_VERIFICATION_REQUIRED` and its teardown restores them.
  A run killed with `Ctrl-C`/`SIGKILL` never reaches the teardown, so the raised limit (600/min) and
  the disabled verification outlive it.
- **The trigger the atomicity specs install.** `test_money_atomicity.py` creates
  `e2e_block_notifications` on `notifications` to prove a purchase rolls back; a killed run leaves
  it in place, and then *every* purchase in the browsed stack fails.

`reset` is idempotent and safe to run at any time: it only moves those keys to their documented
defaults (`PUT /admin/settings` with `null`) and drops the trigger if it exists. `show` prints the
current values so a human can see what a run left behind.

    python /tests/maintenance.py show     → the current values, one per line
    python /tests/maintenance.py reset    → restore the defaults, drop a leftover trigger
"""

from __future__ import annotations

import os
import sys

import httpx
from sqlalchemy import text

import support
from dbtools import create_session

API_URL = os.environ.get("API_BASE_URL") or os.environ.get("API_INTERNAL_URL", "http://api:8000")
ADMIN_EMAIL = os.environ["E2E_ADMIN_EMAIL"]
ADMIN_PASSWORD = os.environ["E2E_ADMIN_PASSWORD"]

#: The keys a browser run raises and restores; `null` in a `PUT` means "the documented default",
#: which is why no number is hard-coded here (a default can change without touching this file).
RESETTABLE_SETTINGS = ("RATE_LIMIT_GENERAL_PER_MINUTE", "EMAIL_VERIFICATION_REQUIRED")

#: The trigger `test_money_atomicity.py` installs.
BLOCK_TRIGGER = "e2e_block_notifications"


def _admin_token(client: httpx.Client) -> str:
    response = support.request(
        client, "POST", "/api/v1/auth/login", json={"email": ADMIN_EMAIL, "password": ADMIN_PASSWORD}
    )
    if response.status_code != 200:
        raise SystemExit(f"admin login failed: {response.status_code} {response.text}")
    return response.json()["access_token"]


def _leftover_trigger() -> bool:
    with create_session() as session:
        found = session.execute(
            text(
                "SELECT COUNT(*) FROM information_schema.triggers "
                "WHERE trigger_schema = DATABASE() AND trigger_name = :name"
            ),
            {"name": BLOCK_TRIGGER},
        ).scalar_one()
    return bool(found)


def _settings(client: httpx.Client, admin: str) -> dict[str, dict[str, object]]:
    """Every platform setting, keyed by name: `{key: {value, default, …}}`."""
    listed = support.request(client, "GET", "/api/v1/admin/settings", token=admin)
    if listed.status_code != 200:
        raise SystemExit(f"settings read failed: {listed.status_code} {listed.text}")
    return {item["key"]: item for item in listed.json()["settings"]}


def show() -> None:
    with _client() as client:
        settings = _settings(client, _admin_token(client))
        for key in RESETTABLE_SETTINGS:
            item = settings.get(key, {})
            print(f"setting {key} = {item.get('value')!r} (default {item.get('default')!r})")
    print(f"trigger {BLOCK_TRIGGER} present = {_leftover_trigger()}")


def reset() -> None:
    with _client() as client:
        admin = _admin_token(client)
        settings = _settings(client, admin)

        # Only the keys that actually drifted are rewritten. `null` means "the documented default",
        # read from the registry rather than hard-coded here, so a default can change without
        # touching this script. Writing every key would put an operator-shaped audit entry in the
        # log on every run.
        drifted = {
            key: None
            for key in RESETTABLE_SETTINGS
            if key in settings and settings[key].get("value") != settings[key].get("default")
        }
        if drifted:
            put = support.request(
                client, "PUT", "/api/v1/admin/settings", token=admin, json={"values": drifted}
            )
            if put.status_code != 200:
                raise SystemExit(f"settings reset failed: {put.status_code} {put.text}")
            print(f"reset {sorted(drifted)}")
        else:
            print("settings already at their defaults")

    if _leftover_trigger():
        with create_session() as session:
            session.execute(text(f"DROP TRIGGER IF EXISTS {BLOCK_TRIGGER}"))
            session.commit()
        print(f"dropped leftover trigger {BLOCK_TRIGGER}")
    else:
        print("no leftover trigger")


def _client() -> httpx.Client:
    return httpx.Client(base_url=API_URL, timeout=30.0)


def main(argv: list[str]) -> int:
    if len(argv) != 1 or argv[0] not in {"show", "reset"}:
        print(__doc__, file=sys.stderr)
        return 2
    if argv[0] == "show":
        show()
    else:
        reset()
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
