#!/usr/bin/env bash
# =============================================================================
# Kuytu — one command for the whole suite.
#
# One topology (2026-12-21: the isolated overlay was removed): the suite runs against the
# **development** stack already running on this machine — same project, same database, same
# Redis, same API. Nothing else is started, so a second build and a second database do not
# exist. `tests/api/maintenance.py reset` runs first, so a run killed earlier cannot leave a
# raised rate limit or a notification trigger behind.
#
# Phases, in order:
#   1. pre-flight: the stack is healthy
#   2. reset what a killed run can leave behind
#   3. bootstrap the admin account
#   4. pytest  (tests/api)
#   5. the worker round trips: AI timeout sweep, outbox dead-letter, the two-dispatcher outbox
#      race (ADR-121), the job lease skip (ADR-145), account finalisation
#   6. Playwright (tests/e2e)
#   7. purge the fixture rows the run wrote (a browser failure cannot clean up after itself)
#
# Usage:
#   scripts/run-tests.sh                # against the development stack
#   scripts/run-tests.sh --rebuild      # build api/worker/web from the tree first
#   scripts/run-tests.sh --down         # ... and stop the stack afterwards
#   scripts/run-tests.sh --only api     # pytest + the worker round trips (no browser run)
#   scripts/run-tests.sh --only e2e     # browser only (assumes the stack is already up)
#   scripts/run-tests.sh --gates        # ... and run the Rust quality gates first
#   scripts/run-tests.sh --coverage     # ... and the Rust line-coverage gate (ADR-107)
#
# Since the cutover (ADR-069/070) the API is the Rust binary. The Python coverage floor retired
# with the Python implementation; `--gates` runs `cargo fmt --check`, `clippy -D warnings` and
# `cargo test --workspace`, which is the gate that replaces it. It needs a Rust toolchain on the
# host (CI runs the same commands in its own job).
#
# `--coverage` is separate and opt-in on purpose: it needs `llvm-tools-preview` plus a pinned
# `cargo-llvm-cov`, and it recompiles the workspace instrumented (~2.5 min cold). CI's `rust` job
# runs exactly this pair of commands, so a red pipeline can be reproduced locally. Never start
# two of these at once: each report holds ~2.7 GB of objects in memory.
#
# Exit codes: 0 success, 1 a gate failed, 2 misuse.
# =============================================================================
set -euo pipefail

# shellcheck source=test-stack-env.sh
. "$(dirname "$0")/test-stack-env.sh"

only="all"
down="0"
gates="0"
coverage="0"
rebuild="0"
while [ $# -gt 0 ]; do
  case "$1" in
    --down) down="1" ;;
    --gates) gates="1" ;;
    --coverage) coverage="1" ;;
    --rebuild) rebuild="1" ;;
    --only)
      shift
      only="${1:-}"
      case "$only" in
        api | e2e) ;;
        *) echo "usage: $0 [--rebuild] [--down] [--gates] [--coverage] [--only api|e2e]" >&2; exit 2 ;;
      esac
      ;;
    -h | --help)
      sed -n '2,45p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      exit 2
      ;;
  esac
  shift
done

use_local_stack

purge_fixtures() {
  # The CLI removes the events the purged fixtures queued. `--no-deps` keeps the running stack
  # alone; the API service supplies image + env.
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps --entrypoint kuytu-admin api \
    purge-e2e-data --yes --keep-email "$TEST_ADMIN_EMAIL"
}

# What a killed run leaves behind: a raised rate limit, a disabled e-mail gate, and the
# notification trigger the atomicity specs install. Idempotent, and it prints what it changed.
reset_residue() {
  echo "==> resetting what a previous run may have left behind"
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps --entrypoint python api-tests \
    /tests/maintenance.py reset
}

# The local mode never builds, which is the point (ADR-105) — but the flip side is that a source
# change is silently tested against the previous image. Measured 2026-11-27: the purge still had
# its old `WHERE 1 = 1` body while the suite reported 328 passed. A host `cargo clippy` proves
# nothing about a container's binary, so compare the image's birth date with the newest source and
# say so. A warning, not a rebuild: the stack belongs to whoever is browsing it.
stale_image_notice() {
  local born newest
  born="$(docker image inspect kuytu-api:latest --format '{{.Created}}' 2>/dev/null || true)"
  [ -n "$born" ] || return 0
  newest="$(find backend/crates backend/migrations frontend/src frontend/public \
    -type f \( -name '*.rs' -o -name '*.sql' -o -name '*.ts' -o -name '*.tsx' -o -name '*.json' \) \
    -newermt "$(date -d "$born" '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo "$born")" \
    -print -quit 2>/dev/null || true)"
  if [ -n "$newest" ]; then
    echo "!! the api image is older than the tree (e.g. $newest)."
    echo "!! this run will test whatever that image contains — not your working copy."
    echo "!! fix: docker compose build api worker web   (or re-run with --rebuild)"
  fi
}

# `--rebuild` builds the three application images before the run. It does not recreate the
# containers: a local run leaves the stack you are browsing alone, and the next `up -d` picks the
# new image up.
rebuild_images() {
  echo "==> building api, worker and web from the working tree"
  "${TEST_COMPOSE[@]}" build api worker web
}

# The Rust gates are the quality floor now (ADR-070). They run on the host, against the same
# source the images are built from.
rust_gates() {
  if ! command -v cargo >/dev/null 2>&1; then
    echo "cargo is required for --gates (install a Rust toolchain, or run the rust job in CI)" >&2
    exit 2
  fi
  echo "==> rust gates (fmt, clippy, tests)"
  (cd backend && cargo fmt --all -- --check)
  (cd backend && cargo clippy --workspace --all-targets -- -D warnings)
  (cd backend && cargo test --workspace)
}

# The line-coverage gate (ADR-107). Same command pair as CI's `rust` job, same floor, so a red
# pipeline is reproducible here. It is `cargo test` instrumented, so it re-runs the tests: use it
# instead of `--gates` when the question is coverage, not in addition to it.
rust_coverage() {
  if ! cargo llvm-cov --version >/dev/null 2>&1; then
    echo "cargo-llvm-cov is required for --coverage (ADR-107):" >&2
    echo "  rustup component add llvm-tools-preview" >&2
    echo "  cargo install cargo-llvm-cov --version 0.9.2 --locked" >&2
    exit 2
  fi
  echo "==> rust line-coverage gate (floor 11.5 %, ADR-107)"
  mkdir -p test-results
  (
    cd backend
    # Two invocations, one build and one test run: the first writes the artefact, the second
    # applies the floor and prints the summary table this operator wants to read.
    cargo llvm-cov --workspace --all-targets \
      --ignore-filename-regex 'src/(main\.rs|bin/)' \
      --lcov --output-path ../test-results/rust-coverage.lcov
    cargo llvm-cov report \
      --ignore-filename-regex 'src/(main\.rs|bin/)' \
      --fail-under-lines 11.5
  )
}

if [ "$gates" = "1" ]; then
  rust_gates
fi

if [ "$coverage" = "1" ]; then
  rust_coverage
fi

if [ "$rebuild" = "1" ]; then
  rebuild_images
fi

# Every mode needs a stack that is actually up, and the check belongs here rather than inside one
# branch: `--only e2e` used to skip it and die on a raw Docker error when the stack was down.
required_services=(api)
if [ "$only" = "all" ] || [ "$only" = "e2e" ]; then
  required_services+=(web)
fi

# The stack is the one being browsed: never rebuild or recreate it behind the operator's back.
for service in "${required_services[@]}"; do
  if ! "${TEST_COMPOSE[@]}" ps --services --filter status=running | grep -qx "$service"; then
    echo "the development stack is not running (no '$service'): docker compose up -d" >&2
    exit 2
  fi
done
if [ "$only" != "e2e" ]; then
  stale_image_notice
  reset_residue
fi

if [ "$only" = "all" ] || [ "$only" = "api" ]; then
  echo "==> bootstrapping the admin account"
  "${TEST_COMPOSE[@]}" --profile test run --rm -T test-admin

  echo "==> copying the payment integrations into the test database"
  "$(dirname "$0")/seed-test-stack.sh"

  echo "==> pytest"
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests

  # Every submission in the suite queues an outbox event while the n8n integration is enabled — and
  # the outbox specs switch it on and leave it on. The dispatcher claims a bounded batch
  # (`delivery_batch_size`, 50), so a queue built by 300+ specs can outgrow one pass: measured
  # 2026-11-25, the first dispatch answered `{"claimed":50,...}` and the round trip's own row was
  # still `pending`, which made `outbox_roundtrip.py dead` fail with "expected 'dead', got
  # 'pending'" while every spec had passed. Clearing here makes each round trip start from the
  # empty queue a fresh stack has, instead of depending on how many specs ran.
  #
  # The queue belongs to the stack the operator browses: `outbox_roundtrip.py prepare` moves its
  # own row to the front instead (ADR-105).

  # The AI timeout sweep has no HTTP endpoint and the test image carries no worker binary, so the
  # only honest way to exercise it is to run the real binary between two HTTP phases (ADR-074).
  echo "==> worker round trip (ai_job_timeout)"
  roundtrip_state="$("${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/worker_roundtrip.py prepare | tail -1)"
  # Twice on purpose: the second run must find nothing left to sweep, which is the only way to
  # prove the refund is not paid twice.
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps worker --once ai_job_timeout
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps worker --once ai_job_timeout
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/worker_roundtrip.py verify "$roundtrip_state"

  # The outbox dead-letter path needs the worker for the same reason (ADR-077). The target port
  # refuses connections, so the failure is immediate and deterministic.
  echo "==> worker round trip (outbox_dispatch)"
  outbox_state="$("${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/outbox_roundtrip.py prepare | tail -1)"
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps worker --once outbox_dispatch
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/outbox_roundtrip.py dead "$outbox_state"
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/outbox_roundtrip.py requeue "$outbox_state"
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps worker --once outbox_dispatch
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/outbox_roundtrip.py settle "$outbox_state"

  # Two dispatchers, one event, exactly one delivery (ADR-121).
  #
  # `claim_due` selected with `FOR UPDATE SKIP LOCKED` and then committed **without an `UPDATE`**, so
  # the lock died at the commit, the row stayed `pending`, and the second dispatcher read the same
  # one: measured three runs out of three, two deliveries and `attempts = 2` for a single event.
  #
  # The discriminator needs no receiver: every dead-letter writes one `outbox_dead` audit row, so
  # "how many dispatchers delivered this" is a `COUNT(*)` over `audit_log`. The target is
  # TEST-NET-1 (RFC 5737), routed nowhere, so each attempt holds its connection for the full
  # `delivery_timeout_seconds` and the overlap is a property of the setup instead of a hope.
  # `</dev/null` on the background runs: without it the shell suspends them for touching the
  # terminal, `wait` returns early, and the verification reads the row before it is written.
  echo "==> worker race (two dispatchers, one event)"
  race_state="$("${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/outbox_race.py prepare | tail -1)"
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps worker --once outbox_dispatch \
    >/dev/null 2>&1 </dev/null &
  race_a=$!
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps worker --once outbox_dispatch \
    >/dev/null 2>&1 </dev/null &
  race_b=$!
  wait "$race_a" "$race_b"
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/outbox_race.py verify "$race_state"

  # The job lease (ADR-145): `run_job` takes a MySQL named lock per job so two workers — or the
  # scheduler and an operator's `--once` — cannot run the same job twice. This phase holds the
  # lock from its own session: the worker must answer `{"skipped":"lease_held"}` (after its 5 s
  # wait), and a run after the release must be a normal summary. The holder sleeps long enough
  # to outlive the worker's container start plus the wait.
  echo "==> worker lease (a held job lock makes --once skip)"
  lease_log="$(mktemp)"
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/worker_lease.py hold-lock 15 >"$lease_log" 2>/dev/null </dev/null &
  lease_holder=$!
  lease_ready="0"
  for _ in $(seq 1 150); do
    if grep -q READY "$lease_log"; then
      lease_ready="1"
      break
    fi
    sleep 0.2
  done
  if [ "$lease_ready" != "1" ]; then
    wait "$lease_holder" || true
    cat "$lease_log" >&2
    rm -f "$lease_log"
    echo "FAIL worker lease: the holder never reported READY" >&2
    exit 1
  fi
  lease_skip="$("${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps worker --once outbox_dispatch)"
  wait "$lease_holder"
  rm -f "$lease_log"
  if ! printf '%s' "$lease_skip" | grep -q 'lease_held'; then
    echo "FAIL worker lease: --once ran while the lease was held: $lease_skip" >&2
    exit 1
  fi
  echo "  while held: $lease_skip"
  lease_run="$("${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps worker --once outbox_dispatch)"
  if ! printf '%s' "$lease_run" | grep -q '"claimed"'; then
    echo "FAIL worker lease: --once did not run after the lease was released: $lease_run" >&2
    exit 1
  fi
  echo "  after release: $lease_run"

  # Account finalisation is the only path through `account_repo::purge`, and it broke silently once
  # (F-97: the statement list named tables ADR-046 had removed). The account is aged past the grace
  # window here because no endpoint can do that.
  echo "==> worker round trip (account_finalise)"
  account_state="$("${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/account_roundtrip.py prepare | tail -1)"
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps worker --once account_finalise
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps api-tests \
    python /tests/account_roundtrip.py verify "$account_state"
fi

if [ "$only" = "all" ] || [ "$only" = "e2e" ]; then
  echo "==> playwright"
  # Created here (not by Docker) so the traces and screenshots land in a directory this user
  # owns; a missing mount point would be created root-owned and break the next run.
  mkdir -p test-results
  # `--no-deps`: the dependency chain would re-run pytest, which just finished above.
  "${TEST_COMPOSE[@]}" --profile test run --rm -T --no-deps e2e
fi

if [ "$only" = "all" ] || [ "$only" = "api" ]; then
  echo "==> purging fixture rows"
  purge_fixtures
fi

if [ "$down" = "1" ]; then
  # Not a `down -v` anywhere: on this project that would delete the development database.
  echo "==> stopping the development stack (docker compose up -d to start it again)"
  "${TEST_COMPOSE[@]}" down
fi

echo "done"
