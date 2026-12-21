# Kuytu Rust API image (ADR-060).
#
# Multi-stage: the builder carries the toolchain, the runtime carries the binary and nothing
# else. The container runs as a non-root user and is health-checked against `/health`.

FROM rust:1.99-slim-bookworm AS builder
WORKDIR /src

# Dependencies first, so a source-only change reuses the compiled crate graph.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# `sqlx::migrate!` embeds this directory at compile time, so it has to be in the build context
# (ADR-069). A missing copy fails the build instead of shipping a binary with no schema history.
COPY migrations ./migrations

RUN cargo build --release --locked --bin kuytu-api --bin kuytu-worker --bin kuytu-admin

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd -r kuytu \
    && useradd -r -g kuytu -d /app -s /usr/sbin/nologin kuytu

WORKDIR /app
COPY --from=builder /src/target/release/kuytu-api /usr/local/bin/kuytu-api
COPY --from=builder /src/target/release/kuytu-worker /usr/local/bin/kuytu-worker
COPY --from=builder /src/target/release/kuytu-admin /usr/local/bin/kuytu-admin

# ── Worker image ────────────────────────────────────────────────────────────
# The arq replacement (wave W9). Same runtime base, no port and no healthcheck: it serves nothing
# HTTP, exactly like the Python `worker` service.
FROM runtime AS worker
USER kuytu
ENTRYPOINT ["kuytu-worker"]

# ── API image ───────────────────────────────────────────────────────────────
FROM runtime AS api
USER kuytu

# The port is a runtime value (API_PORT); the default only makes `docker run` usable alone.
ARG API_PORT=8000
ENV API_PORT=${API_PORT}
EXPOSE ${API_PORT}

HEALTHCHECK --interval=30s --timeout=10s --start-period=10s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${API_PORT}/health" || exit 1

ENTRYPOINT ["kuytu-api"]

# ── Coverage image (ADR-108) ────────────────────────────────────────────────
# The same binary with `-C instrument-coverage`, so a request-driven run can report line coverage
# for the code that actually served it. Never shipped: nothing references this stage and the
# production build asks for `target: api`.
#
# It carries its own builder because the flags differ: a shared one would poison the Docker layer
# cache for the release build (different RUSTFLAGS mean a full recompile, in both directions).
FROM rust:1.99-slim-bookworm AS builder-coverage
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY migrations ./migrations
# `--profile coverage` is declared in Cargo.toml: no strip, line tables, no LTO, unwind on panic.
ENV RUSTFLAGS="-C instrument-coverage"
RUN cargo build --profile coverage --locked --bin kuytu-api

FROM runtime AS api-coverage
USER root
# `/tmp` is writable by the runtime user, but the directory has to exist before the process starts:
# LLVM does not create the parent of `LLVM_PROFILE_FILE`.
RUN mkdir -p /tmp/cov && chown kuytu:kuytu /tmp/cov
USER kuytu

COPY --from=builder-coverage /src/target/coverage/kuytu-api /usr/local/bin/kuytu-api

ARG API_PORT=8000
ENV API_PORT=${API_PORT}
# One file per process id: `docker compose stop` sends SIGTERM, the process exits cleanly, and the
# profile is written on the way out (measured 2026-11-28: 7.4 MB after 7 requests).
ENV LLVM_PROFILE_FILE=/tmp/cov/api-%p-%m.profraw
EXPOSE ${API_PORT}

HEALTHCHECK --interval=30s --timeout=10s --start-period=10s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${API_PORT}/health" || exit 1

ENTRYPOINT ["kuytu-api"]

