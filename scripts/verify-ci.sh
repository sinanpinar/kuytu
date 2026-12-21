#!/usr/bin/env bash
# =============================================================================
# Kuytu — run every CI job on this machine, in the order CI runs them.
#
#   scripts/verify-ci.sh                 # everything except the browser suite (~9 min)
#   scripts/verify-ci.sh --with-e2e      # ... and Playwright (~33 min more)
#   scripts/verify-ci.sh --only rust     # one job: rust | api | frontend
#
# Why this exists. `.github/workflows/ci.yml` has three jobs plus a nightly browser
# suite, and a local `cargo test` + `npm run typecheck` covers about half of them. The
# steps nobody runs locally are the ones that surprise: the audit-vocabulary drift
# check, the llvm-cov line floor, `check:legal`, the compose-file validation, and the
# API suite with its four worker round trips. Every one of them is cheap; skipping them
# is what turns a push into a red pipeline twenty minutes later.
#
# Two facts about the API job that matter more than they look:
#
#   1. CI starts with **no volumes**, so its database holds only the seed. A laptop
#      stack that has been browsed for a while carries 122 users and 14 plans, and a
#      spec that depends on either fails there and passes on the laptop. Run this script
#      against the stack you intend to ship from; volumes are never dropped here.
#   2. `docker compose run` allocates a TTY by default, so a run started from a hook or a
#      `&` suspends itself with SIGTTIN and waits for ever without printing anything.
#      `run-tests.sh` passes `-T` for that reason; this script also redirects stdin from
#      `/dev/null` so it can be driven headless.
#
# Every step prints PASS/FAIL and the script keeps going, so one run reports every broken
# gate rather than the first. Exit 0 only when all of them passed.
# =============================================================================
set -uo pipefail

cd "$(dirname "$0")/.."

only="all"
with_e2e=0
while [ $# -gt 0 ]; do
  case "$1" in
    --only) only="${2:-}"; shift 2 ;;
    --with-e2e) with_e2e=1; shift ;;
    -h|--help) sed -n '2,34p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$only" in
  all|rust|api|frontend) : ;;
  *) echo "--only takes rust, api or frontend" >&2; exit 2 ;;
esac

pass=0
fail=0
failed_names=()

# One labelled check. `run_step NAME CMD...` — the command's own output is shown, so a
# failure can be read without re-running anything.
run_step() {
  local name="$1"; shift
  printf '\n\033[1m> %s\033[0m\n' "$name"
  if "$@" </dev/null; then
    printf '\033[32m  PASS\033[0m %s\n' "$name"
    pass=$((pass + 1))
  else
    local code=$?
    printf '\033[31m  FAIL\033[0m %s (exit %d)\n' "$name" "$code"
    fail=$((fail + 1))
    failed_names+=("$name")
  fi
}

wants() { [ "$only" = "all" ] || [ "$only" = "$1" ]; }

printf '\n=== CI verification: %s ===\n' "$only"

# -- rust job -----------------------------------------------------------------
if wants rust; then
  run_step 'rust: fmt' bash -c 'cd backend && cargo fmt --all -- --check'
  run_step 'rust: audit vocabulary in step with the writers' \
    python3 backend/scripts/audit_vocabulary.py --check
  run_step 'rust: clippy -D warnings' \
    bash -c 'cd backend && cargo clippy --workspace --all-targets -- -D warnings'
  # The CI floor, not `cargo test`: the same suite plus the line gate (ADR-107).
  run_step 'rust: llvm-cov line floor 11.5%' bash -c \
    'cd backend && cargo llvm-cov --workspace --all-targets \
       --ignore-filename-regex "src/(main\.rs|bin/)" --fail-under-lines 11.5'
fi

# -- api job ------------------------------------------------------------------
if wants api; then
  run_step 'api: compose file is valid (base + test profile)' bash -c '
    docker compose config -q &&
    docker compose --profile test config -q'

  # The command CI runs: pytest and the four worker round trips (AI timeout sweep,
  # outbox dead-letter, the two-dispatcher race, account finalisation). `--only api` is
  # the whole of that; `pytest` alone is not.
  run_step 'api: suite + worker round trips' \
    scripts/run-tests.sh --only api

  # CI's own construct, kept verbatim: `${API_PORT}` has to expand **inside** the
  # container, where compose set it. Wrapping this in another `bash -c` would make the
  # outer shell read its own (unset) variable and ask a nonsense URL -- measured here as
  # `curl: (3) URL using bad/illegal format`.
  parity_check() {
    docker compose --profile test exec -T api \
      sh -c 'curl -fsS "http://127.0.0.1:${API_PORT}/openapi.json"' \
      > /tmp/verify-ci-openapi.json &&
      python3 backend/scripts/openapi_parity.py --live /tmp/verify-ci-openapi.json --require-complete
  }
  run_step 'api: OpenAPI parity against the frozen contract' parity_check

fi

# -- frontend job -------------------------------------------------------------
if wants frontend; then
  # CI runs `npm ci`, which throws node_modules away and reinstalls. `--dry-run` proves
  # what `npm ci` proves — that the lockfile and package.json agree — without destroying
  # a working tree that is not the thing under test.
  run_step 'frontend: lockfile agrees with package.json (npm ci --dry-run)' \
    bash -c 'cd frontend && npm ci --dry-run >/dev/null'
  run_step 'frontend: typecheck' bash -c 'cd frontend && npm run typecheck'
  run_step 'frontend: lint' bash -c 'cd frontend && npm run lint'
  run_step 'frontend: format:check' bash -c 'cd frontend && npm run format:check'
  run_step 'frontend: legal configuration' bash -c 'cd frontend && npm run check:legal'
fi

# -- browser job (nightly) ----------------------------------------------------
if [ "$with_e2e" = 1 ]; then
  run_step 'browser: Playwright (nightly suite)' \
    scripts/run-tests.sh --only e2e
fi

# -- summary ------------------------------------------------------------------
printf '\n=== %d passed, %d failed ===\n' "$pass" "$fail"
if [ "$fail" -gt 0 ]; then
  for name in "${failed_names[@]}"; do printf '  \033[31mFAIL\033[0m %s\n' "$name"; done
  printf '\n'
  exit 1
fi
printf '\033[32mevery CI job passed locally\033[0m\n\n'
exit 0
