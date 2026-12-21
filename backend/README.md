# `backend` — the Rust backend

This is the backend. The workspace holds `kuytu-core` (config, crypto, error envelope, MySQL
pool, Redis, middleware) and `kuytu-api` (routes, services, repositories, three binaries). The
Python/FastAPI implementation it replaced is gone.

```bash
cargo test --workspace                                   # unit + Python-vector compatibility tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check

# the stack the suite runs against (docker compose up -d first)
docker compose --profile test run --rm api-tests                  # the black-box suite

# the schema, without starting the API
docker compose --profile test run --rm --no-deps --entrypoint kuytu-admin api migrate

# the black-box suite against this server
docker compose --profile test run --rm --no-deps --entrypoint python api-tests -m pytest /tests -q

# the frozen HTTP contract
python3 scripts/openapi_parity.py http://127.0.0.1:8000/openapi.json --require-complete
```

| Binary | Purpose |
| ------ | ------- |
| `kuytu-api` | the HTTP server (compose `api`) |
| `kuytu-worker` | the nine scheduled jobs, `--once <job>` / `--list` (compose `worker`) |
| `kuytu-admin` | `create-admin`, `migrate`, `purge-e2e-data`, `verify-moderation-cases`, service accounts |

`migrations/` is the schema history: `0001_baseline_2026_11_08.sql` is the whole thing (40 tables,
422 columns, 21 `CHECK` constraints, plus the reference rows). `sqlx::migrate!` embeds it at compile
time, so the Dockerfile copies the directory and a deployment cannot run SQL newer than its image.
`migrations/_alembic_history/` is the archived Alembic chain — history, never replayed.

`openapi.golden.json` is the frozen contract exported from the retired Python application; do not edit
it by hand. `scripts/generate-compat-vectors.py` regenerates the crypto fixtures from the **Python**
libraries (they are frozen, so this is a deliberate act; the script explains how to recover them from
git history).
