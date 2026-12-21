#!/usr/bin/env bash
# Shared setup for the test-stack scripts — sourced, never executed on its own.
#
# One place decides which Compose files, which project name and which profile a run uses, so
# `run-tests.sh` and `seed-test-stack.sh` cannot drift apart.
#
# There is one topology (2026-12-21: the isolated overlay was removed): the suite runs against
# the project already running on this machine — same database, same Redis, same API container.
# The test services live in `docker-compose.yml` under the `test` profile.

# shellcheck shell=bash

cd "$(dirname "${BASH_SOURCE[0]}")/.."

use_local_stack() {
  TEST_COMPOSE=(docker compose -p "${COMPOSE_PROJECT_NAME:-kuytu}")
  export ISOLATED=0
  # The test services live in the base file under this profile; the product does not.
  export COMPOSE_PROFILES=test
}

env_value() {
  # Read one key from the repository-root .env without exporting the whole file.
  grep -E "^$1=" .env | head -1 | cut -d= -f2-
}

use_local_stack

TEST_ADMIN_EMAIL="$(env_value E2E_ADMIN_EMAIL)"
if [ -z "$TEST_ADMIN_EMAIL" ]; then
  echo "E2E_ADMIN_EMAIL is missing from .env" >&2
  exit 2
fi
export TEST_ADMIN_EMAIL
