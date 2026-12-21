"""The worker job lease, end to end: a held lock makes `--once` skip (ADR-145).

`service/worker::run_job` takes a MySQL named lock (`kuytu_worker_<job>`) on a dedicated
connection before it runs a job and releases it afterwards, so two worker processes — or the
scheduler and an operator's `--once` — never run the same job at the same time. `scripts/run-tests.sh`
holds that lock from this script's own session while it runs
`kuytu-worker --once outbox_dispatch`:

    python /tests/worker_lease.py hold-lock 15      → prints READY, holds, prints RELEASED
    kuytu-worker --once outbox_dispatch          → {"skipped":"lease_held"}
    (after RELEASED) kuytu-worker --once outbox_dispatch → {"claimed":…}

The skip is observable without an event: the summary the binary prints is the contract
(`{"skipped":"lease_held"}`); the run after the release is a normal summary with `claimed`.
"""

from __future__ import annotations

import sys
import time

from sqlalchemy import text

from dbtools import create_session

# The same job `run-tests.sh` drives with `--once`; the lock name is `worker::lock_name` in Rust.
JOB = "outbox_dispatch"
LOCK_NAME = f"kuytu_worker_{JOB}"


def hold_lock(seconds: int) -> int:
    """Hold `LOCK_NAME` on one session for `seconds`, printing READY / RELEASED for the shell.

    The session keeps its transaction open (no commit until the release), so the connection that
    took the lock is the one that releases it — a `GET_LOCK` is per session, not per database.
    """
    session = create_session()
    try:
        acquired = session.execute(
            text("SELECT GET_LOCK(:name, 0)"), {"name": LOCK_NAME}
        ).scalar_one()
        if acquired != 1:
            raise SystemExit(f"GET_LOCK({LOCK_NAME}) answered {acquired!r}, expected 1")
        print("READY", flush=True)
        time.sleep(seconds)
        released = session.execute(
            text("SELECT RELEASE_LOCK(:name)"), {"name": LOCK_NAME}
        ).scalar_one()
        session.commit()
        if released != 1:
            raise SystemExit(f"RELEASE_LOCK({LOCK_NAME}) answered {released!r}, expected 1")
        print("RELEASED", flush=True)
        return 0
    finally:
        session.close()


def main(argv: list[str]) -> int:
    if len(argv) != 3 or argv[1] != "hold-lock":
        raise SystemExit("usage: worker_lease.py hold-lock <seconds>")
    return hold_lock(int(argv[2]))


if __name__ == "__main__":
    sys.exit(main(sys.argv))
