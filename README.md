# Kuytu

A serialised fiction platform: readers discover stories, authors write and publish chapters,
moderators review submissions, and an admin area handles money, roles and the audit trail.

## Deployment

The product is published through a **Cloudflare Tunnel**: the `cloudflared` service in
`docker-compose.yml` (no profile — it starts with `docker compose up -d`) routes
`kuytu.space` → `http://web:3000` and `api.kuytu.space` → `http://api:8000` inside the Compose
network, with TLS terminated at Cloudflare. It needs the tunnel token in `.env`
(`TUNNEL_TOKEN`) and the two public hostnames configured in Cloudflare Zero Trust (Tunnels →
the tunnel → Public hostnames).

```bash
# from the repository root, with a filled .env (TUNNEL_TOKEN included)
docker compose up -d --build
```

`docker compose up -d --build` starts MySQL, Redis, the API, the worker, the web app and the
tunnel connector. `SITE_URL`, `DOMAIN_NAME` and `API_DOMAIN` point at `kuytu.space` /
`api.kuytu.space`; `TRUST_PROXY_HEADERS=1` and `COOKIE_SECURE=1` match the proxied HTTPS
deployment. `NEXT_PUBLIC_SITE_URL` is inlined by Next.js at build time, so the web image must be
rebuilt (`--build`) whenever the public origin changes.

The test runners (`test-admin`, `api-tests`, `e2e`) live in the same file behind
`profiles: ["test"]`, so a bare `docker compose up -d` never starts them.

NOWPayments, SMTP/Resend and n8n are configured exclusively from **Admin → Integrations** after the
first administrator signs in. Their URLs, API keys and webhook secrets are encrypted at rest with
`SETTINGS_ENCRYPTION_KEY`; no integration value belongs in an `.env` file.

| Layer      | Technology                                                                   |
| ---------- | ---------------------------------------------------------------------------- |
| API        | Rust 2024, axum 0.8, tokio, sqlx 0.9 (MySQL), `jsonwebtoken` — `backend/`     |
| Data       | MySQL 8 (source of truth), Redis 7 (cache, sessions, rate limits, counters)   |
| Worker     | `kuytu-worker` (second binary, in-process clock, nine cron jobs)           |
| Web        | Next.js 16 (App Router, standalone output), React 19, Tailwind 4, TypeScript |
| Auth       | JWT access token (15 min) + rotating refresh token (30 days, sliding) in an httpOnly cookie |
| Payments   | Provider registry: mock (development) + NOWPayments (crypto, hosted invoice) |
| Tests      | pytest + httpx (API), Playwright (real browser), `cargo test` — all against the Docker stack |

## Quick start (one command)

```bash
cp .env.example .env                          # the only environment file
# edit .env and replace every CHANGE_ME with a real value
docker compose up -d --build
# optional, only for `npm run dev` on the host:
cp frontend/.env.example frontend/.env
```

`docker compose up -d --build` starts MySQL, Redis, the API, the worker, the web app and the
Cloudflare Tunnel connector. The API applies `backend/migrations/` itself before serving, so a
fresh clone needs no manual migration step. Once every container reports `healthy`:

- web app — https://kuytu.space (through the tunnel); locally `http://127.0.0.1:3000`
- API — https://api.kuytu.space (through the tunnel); locally `http://127.0.0.1:8000`

The test services live in the same compose file under the `test` profile. Create the first staff
account (the API cannot bootstrap an admin over HTTP):

```bash
docker compose exec api kuytu-admin create-admin \
  --email "$ADMIN_EMAIL" --username "$ADMIN_USERNAME" --password "$ADMIN_PASSWORD"
```

Set the three variables in your shell (or pass the values directly); never commit a real
password or email to the repository.

The command is idempotent: it creates the account once and promotes it on later runs without
resetting the password.

## Tests

The suite runs against the real Docker stack already on this machine — no mocks, no in-process
database. `scripts/run-tests.sh` starts with `tests/api/maintenance.py reset`, which undoes what a
killed run left behind (a raised rate limit, a disabled e-mail gate, the atomicity trigger):

```bash
scripts/run-tests.sh
```

That single command runs in order:

1. `test-admin` — creates/promotes the `e2e_admin@kuytu.dev` bootstrap admin,
2. `api-tests` — the pytest specs over real HTTP (also verifies MySQL rows and Redis keys),
3. the worker round trips — AI timeout sweep, outbox dead-letter, the two-dispatcher race, the
   job lease skip and account finalisation through the real `kuytu-worker --once <job>`,
4. `e2e` — Playwright tests driving Chromium against the production Next.js build (2 skip by
   design: the AI round trip needs n8n to call back into this stack, and the crypto redirect needs a
   provider the API suite leaves disabled),
5. `purge-e2e-data` — removes the fixture rows the run wrote.

The crypto scenarios run against the NOWPayments account whose credentials live encrypted in MySQL
(Admin → Integrations), so a checkout mints a real invoice on the sandbox (or production) endpoint
and the API re-reads its authoritative state before crediting anything. Without saved credentials
those scenarios skip themselves; the other tests do not need them.

Run one suite on its own when iterating (against the development stack):

```bash
docker compose --profile test run --rm api-tests                     # pytest only
docker compose --profile test run --rm api-tests -k test_content     # one module
cd backend && cargo fmt --all -- --check                          # Rust formatting
cd backend && cargo clippy --workspace --all-targets -- -D warnings
cd backend && cargo test --workspace                              # unit + compat vectors
```

Test artefacts (traces, screenshots) are written to `./test-results`.

## Before a launch

Four checks that are not part of the test suite, because each one needs a real decision or a real
provider:

```bash
# 1. Legal configuration: identity, postal address and the five contact mailboxes.
#    Fails while a value is unset (the pages omit what they cannot fill, they never print a
#    placeholder). Also fails on a drift between the published terms version and the backend's
#    DEFAULT_TERMS_VERSION - that one must never be skipped.
cd frontend && npm run check:legal -- --require-complete

# 2. Compose file parses and the tunnel configuration is complete (TUNNEL_TOKEN set, hostnames
#    kuytu.space / api.kuytu.space trusted).
docker compose config -q
grep -q '^TUNNEL_TOKEN=.\+' .env && echo "TUNNEL_TOKEN is set" || echo "TUNNEL_TOKEN is empty"
curl -fsS https://api.kuytu.space/ready && curl -fsSI https://kuytu.space/terms | head -1

# 3. Back up, then prove the backup restores. A dump that has never been loaded is not a backup.
scripts/backup-db.sh
gunzip -c backups/db/<file>.sql.gz | docker compose exec -T mysql \
  sh -c 'mysql -u root -p"$MYSQL_ROOT_PASSWORD" kuytu_restore_check'
```

The fourth is not a command: one real paid invoice on the configured payment provider, because a
sandbox or stub proves the code path but never the merchant account.

## Legal pages

`/terms`, `/privacy`, `/content-rules`, `/dmca`, `/refunds` and `/contact` are published documents
with a version line, a table of contents and `article` metadata. The prose lives in
`frontend/src/messages/legal/`, the operator identity and mailboxes in
`frontend/src/lib/legal/operator.json` — that one file is the only thing to fill in, and its
`_readme` explains the second step (the CI variable `LEGAL_CONFIG_COMPLETE=true`).

## Repository layout

```
backend/    the backend: Cargo workspace (kuytu-core + kuytu-api), the three binaries
               (kuytu-api, kuytu-worker, kuytu-admin), sqlx migrations, Dockerfile
frontend/      Next.js app (App Router, BFF routes under src/app/api)
tests/         api/ (pytest, own image), e2e/ (Playwright)
memory-bank/   project reference notes (kept on disk, git-ignored)
.clinerules/   project rules (kept on disk, git-ignored)
docker-compose.yml   the single compose file: product, tunnel connector and the test profile
```

## Documentation

The project's reference notes live in `memory-bank/`, which is **not versioned** (git-ignored).
The tracked entry point is this README; `memory-bank/` carries the deeper per-area notes:

| Read | For |
| ---- | --- |
| `memory-bank/README.md` | The index of the notes left on disk |
| `memory-bank/projectbrief.md` | What this product is, who it is for, scope |
| `memory-bank/productContext.md` | Users, flows and the UI's intent |
| `memory-bank/systemPatterns.md` | Architecture, layers and invariants |
| `memory-bank/techContext.md` | Stack, ports, commands, configuration |
| `memory-bank/reference/` | Deep per-area notes: API, database, auth, payments, frontend, automation, AI, e-mail, deployment, testing |


## Configuration

**Bootstrap configuration** lives in two templates:

| File | Purpose |
| --- | --- |
| `.env` | The only file the stack reads: Compose values, MySQL/Redis, bootstrap secrets, deployment topology and the test fixtures (git-ignored). |
| `.env.example` | The same keys with placeholders and a one-line comment per variable. |
| `frontend/.env` | Optional host-only file for `npm run dev` (API URL and the dev mock secret). Containers get these values from Compose. |

`docker compose` reads the root `.env` for interpolation **and** passes the same file to the
API, worker and test containers through `env_file`. Only in-network values differ there
(`DB_HOST=mysql`, `REDIS_HOST=redis`, `API_HOST`/ports); they are defined in
`docker-compose.yml`, so there is one `.env` and nothing else. A binary run on the host reads the
same file through `Config::from_env` (or `ENV_FILE=/path/to/.env`).

**Runtime settings** (earnings, coin limits, pagination, token lifetimes, rate limits, e-mail
policy, automation policy, report thresholds) are not environment variables: they live in the
`settings` table and are managed from **Admin → Settings**. External services — n8n,
NOWPayments and the SMTP relay — live in the same table under their own `service` and are
edited in **Admin → Integrations**. Values apply immediately
(the services read them through a short-lived cache) and every change is audited. The
documented code defaults apply until an administrator overrides a key, so a fresh deployment
behaves exactly like the shipped defaults.

The Compose stack is a development setup (`APP_ENV=development`): API docs are enabled, rate
limits are generous enough for the browser suite, and two payment providers are exposed — the
mock one (development only) and NOWPayments once it is enabled in **Admin → Integrations**.
The panel stores the API URL, API key and IPN secret encrypted in MySQL; the
only integration bootstrap value is `SETTINGS_ENCRYPTION_KEY`, generated with:

```bash
python -c "import secrets,base64; print(base64.urlsafe_b64encode(secrets.token_bytes(32)).decode())"
```

The API and the worker refuse to start when it is missing or not a 32-byte URL-safe base64
key. Keep it in a secret manager and back it up: without the original key, every stored
integration secret must be entered again.

> **2026-11-10 provider change (ADR-052):** crypto checkout moved from a self-hosted BTCPay
> Server to NOWPayments. The old regtest tunnel no longer serves payment traffic; until a real
> NOWPayments key is saved and `enabled`, the crypto button is simply absent. Connection map,
> endpoints, statuses and troubleshooting:
> [`memory-bank/reference/payments.md`](memory-bank/reference/payments.md).

Before exposing it, set `APP_ENV=production` with strong secrets. The mock provider is then
unavailable automatically, and NOWPayments must be configured and enabled in the admin panel
before checkout can use it. Startup also logs every other misconfiguration it finds
(`Settings.check_production`) and disables the docs.
