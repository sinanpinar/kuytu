# Tests

Two suites, both against the **running Docker stack** — no mocks, no in-process database:

```
tests/
├── api/            pytest + httpx  (HTTP API, MySQL rows, Redis keys)
│   ├── conftest.py fixtures: client, admin, author, reader, moderator, published,
│   │                db, redis_client, cleanup, per-test rate-limit reset
│   ├── support.py  request helpers, unique e2e_ names, story/chapter factories
│   ├── cleanup.py  removes every e2e_ row (and e2e_ webhook deliveries) at the end
│   └── test_*.py   infra, auth, roles, content, social, moderation, money, crypto, ads,
│                   redis, persistence
└── e2e/            Playwright (Chromium) against the production Next.js build
    ├── playwright.config.ts
    ├── support.ts   API setup helpers, age-gate cookie, sign-in helper
    └── specs/       auth, studio, reader, moderation, admin, crypto, journey
```

Crypto coverage talks to the external BTCPay Server regtest stack (`btcpay-regtest`,
`btcpay-dev` network) exactly as the application does. Start that project first; the API
suite and browser suite both join the same network.

## Running

```bash
scripts/run-tests.sh              # the whole suite against the running stack
scripts/run-tests.sh --down       # ... and stop the stack afterwards
scripts/run-tests.sh --only api   # pytest only
scripts/run-tests.sh --only e2e   # browser only (the stack must already be up)
```

The script runs against the stack already on this machine (`docker compose up -d` first): it
bootstraps the admin account and purges the fixture rows before and after the run. The test
services live in `docker-compose.yml` under the `test` profile.

Individual suites run through the `test` profile. `docker compose --profile test run --rm <service>`
re-runs its dependencies, so pass `--no-deps` once the stack is healthy:

```bash
docker compose --profile test run --rm api-tests                    # all API tests
docker compose --profile test run --rm api-tests -k test_content    # one module
docker compose --profile test run --rm test-admin                   # bootstrap the admin
docker compose --profile test run --rm --no-deps e2e npx playwright test specs/crypto.spec.ts
```

The crypto scenarios need a NOWPayments integration saved in Admin → Integrations (they skip
themselves without one).

Test code is mounted into the containers (`tests/api`, `tests/e2e/specs`), so an edit runs without
rebuilding; only changes to `tests/api/requirements.txt`, `package.json`, a spec's Docker context
or a Dockerfile need `docker compose --profile test build`.

## Conventions

- **Test data** carries the `e2e_` prefix (usernames, emails, story titles, slugs, plans).
  `scripts/run-tests.sh` purges it with `kuytu-admin purge-e2e-data --yes` before the run and
  again after it (ADR-029, ADR-070), so a crashed run cannot leave rows behind for the next one.
- **The purge** lives in `backend/crates/kuytu-api/src/service/maintenance.rs`; there is no
  second implementation (`tests/api/cleanup.py` was removed at the cutover). It deletes and commits,
  and `--dry-run` (delete, then roll back) reports exactly what would go.
- **Rate limits** are reset before each API test (`ratelimit:*` in Redis) because the limiter
  buckets by client IP + path. The rate-limit tests create their own burst.
- **The bootstrap admin is never deleted** by cleanup: the browser suite needs it afterwards.
- **E-mail policy and rate limits for a browser run** — a browser test cannot read a mailbox, so
  `global-setup.ts` switches `EMAIL_VERIFICATION_REQUIRED` off (legacy accounts) and raises
  `RATE_LIMIT_GENERAL_PER_MINUTE` to 600 (one shared IP, and prefetching multiplies the
  `/users/me` calls); `global-teardown.ts` restores whatever was captured in
  `/test-results/e2e-settings.json`. A run that is killed (`timeout`, Ctrl-C) never reaches the
  teardown: put both values back from **Admin → Settings** before you trust a manual test. The
  codes reach the browser through the development-only `verification_code` field (ADR-023), so no
  flag can make sign-up "skip verification". The API suite restores its own flags in a `finally`
  block, so it is safe.
- Assert **behaviour**, not implementation: status codes and error codes from the API, visible
  text and URLs in the browser. If a test fails, fix the product — do not relax the assertion.
- Artefacts: traces and screenshots are written to `./test-results/playwright` (mounted into the
  container). The container runs as your user (`E2E_UID`/`E2E_GID`, default 1000) so the files are
  never root-owned; override the two variables when your uid differs.

## Adding a browser for more coverage

```yaml
# docker-compose.yml, e2e service
environment:
  PLAYWRIGHT_ALL_BROWSERS: "1"
```
and add the corresponding projects (WebKit/Firefox) to `tests/e2e/playwright.config.ts`; the
official `mcr.microsoft.com/playwright` image already contains them.

## AI story generation (model-free)

`test_ai_generation.py` covers money and the job state machine; `test_ai_generation_flow.py`
replays exactly what the n8n workflow posts (`start`, `progress`, `result`, `failure`) for every
scenario the mock workflow can produce, so a delivery bug is caught without a model:

| Scenario | Test |
| -------- | ---- |
| every chapter in one result | `test_every_requested_chapter_completes_in_one_round` |
| last chapter missing → top-up | `test_a_missing_last_chapter_is_topped_up_and_the_story_completes` |
| chapter 2 missing → prefix rule | `test_a_failure_in_the_middle_delivers_only_the_prefix` |
| nothing generated → refund | `test_a_round_without_chapters_fails_and_refunds_everything` |

Two things to know before running them:

- **Stop the worker before the API suite and start it again afterwards**
  (`docker compose stop worker` / `docker compose start worker`). It keeps dispatching
  `outbound_events`, so every job a test creates is *also* delivered to the real n8n, and the
  mock workflow answers in about a second: its callbacks then interleave with the assertions and
  the extra load makes unrelated tests hit their read timeout. With the worker paused the suite
  is deterministic (`191 passed` on 2026-10-30) and finishes in about a third of the time.
- `tests/e2e/specs/ai-story.spec.ts` ends with a real generation through the UI. It needs n8n to
be reachable and the mock path active (`memory-bank/workflows/README.md`); with a real model it
simply takes longer, which is why the test raises its own timeout.
