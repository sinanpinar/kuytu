#!/usr/bin/env bash
# =============================================================================
# Kuytu — copy the payment/automation integrations into the test database.
#
# The test stack has its own schema, so it starts with no provider settings: the crypto scenarios
# would then answer PAYMENT_PROVIDER_UNAVAILABLE instead of exercising NOWPayments.
#
# Since ADR-049 the platform and the integrations share one `settings` table, so what travels is
# every row whose `service` is neither `'app'` (platform policy) nor `'smtp'` (the mail relay).
# Only those are copied, on purpose:
#   - the secret values are AES-256-GCM ciphertext and both stacks read the same
#     SETTINGS_ENCRYPTION_KEY from the one root `.env`, so the bytes transfer unchanged;
#   - the platform rows (`service = 'app'`) are *not* copied: they carry live behaviour such as
#     rate limits, and a test stack must look like a fresh deployment;
#   - the `smtp` rows are *not* copied either (ADR-056): they hold a real relay credential and a
#     sender address, and a test stack must never be able to mail a real inbox. It starts with
#     the integration disabled, which is exactly what the suites want.
#
# `updated_by` points at a `users` row, and the test database has a different set of accounts,
# so the copy remaps it onto the bootstrap admin (create it first: `run-tests.sh` does).
#
# Usage: scripts/seed-test-stack.sh
# Exit codes: 0 copied or nothing to copy, 1 a real failure.
# =============================================================================
set -euo pipefail

# shellcheck source=test-stack-env.sh
. "$(dirname "$0")/test-stack-env.sh"

source_db="$(env_value DB_NAME)"
target_db="${source_db}_e2e"
scratch_db="${target_db}__seed"

if [ "$ISOLATED" = "0" ]; then
  # Local mode: the suite runs against the development database, which already holds the
  # operator's provider rows — copying a schema onto itself would be pointless and risky.
  echo "==> local mode: the stack already carries its provider settings, nothing to copy"
  exit 0
fi

echo "==> copying provider settings: ${source_db} (development stack) -> ${target_db}"

# CI has no development stack: the run then starts with no integrations, and every scenario that
# needs one skips itself (`test_crypto.py` skips when NOWPayments is not enabled). Exiting cleanly
# is what lets the same command run on a laptop and on a runner.
if [ -z "$(docker compose -f docker-compose.yml ps -q mysql 2>/dev/null || true)" ]; then
  echo "    no development stack is running: nothing to copy"
  exit 0
fi

# The two stacks are separate MySQL servers, so the values travel as a dump streamed through a
# pipe — never written to a file, so the encrypted secrets never touch the disk.
dev_mysql=(
  docker compose -f docker-compose.yml exec -T mysql
)
test_mysql() {
  "${TEST_COMPOSE[@]}" exec -T mysql sh -c "$1"
}

test_mysql "mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" --batch --skip-column-names \
  -e \"SELECT id FROM ${target_db}.users WHERE email = '${TEST_ADMIN_EMAIL}' LIMIT 1\"" > /tmp/seed-admin-id
admin_id="$(tail -1 /tmp/seed-admin-id)"
rm -f /tmp/seed-admin-id
if [ -z "$admin_id" ]; then
  echo "the bootstrap admin ${TEST_ADMIN_EMAIL} is missing from ${target_db}." >&2
  echo "run '${TEST_COMPOSE[*]} --profile test run --rm -T test-admin' first." >&2
  exit 1
fi
echo "    bootstrap admin id: ${admin_id}"

# A scratch schema holds the raw dump. `CREATE TABLE ... LIKE` copies the columns but not the
# foreign keys, so the development `updated_by` ids do not have to exist here; the copy below
# remaps them onto the bootstrap admin.
test_mysql "mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" -e \"
  DROP DATABASE IF EXISTS ${scratch_db};
  CREATE DATABASE ${scratch_db};
  CREATE TABLE ${scratch_db}.settings LIKE ${target_db}.settings;
\"" 2>/dev/null

rows="$(
  "${dev_mysql[@]}" sh -c "mysqldump -uroot -p\"\$MYSQL_ROOT_PASSWORD\" --no-create-info \
    --skip-add-locks --skip-comments ${source_db} settings 2>/dev/null" \
    | test_mysql "mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" ${scratch_db} >/dev/null 2>&1; \
        mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" --batch --skip-column-names \
        -e \"SELECT COUNT(*) FROM ${scratch_db}.settings WHERE service NOT IN ('app', 'smtp')\"" | tail -1 || true
)"
echo "    source rows: ${rows:-0}"

if [ "${rows:-0}" = "0" ]; then
  test_mysql "mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" -e \"DROP DATABASE IF EXISTS ${scratch_db};\"" 2>/dev/null
  echo "nothing to copy: the development stack has no provider settings"
  exit 0
fi

test_mysql "mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" -e \"
  INSERT INTO ${target_db}.settings
    (service, setting_key, value, is_secret, updated_by, updated_at)
  SELECT service, setting_key, value, is_secret, ${admin_id}, updated_at
  FROM ${scratch_db}.settings WHERE service NOT IN ('app', 'smtp')
  ON DUPLICATE KEY UPDATE
    value = VALUES(value),
    is_secret = VALUES(is_secret),
    updated_by = VALUES(updated_by),
    updated_at = VALUES(updated_at);
  DROP DATABASE ${scratch_db};
\"" 2>/dev/null

test_mysql "mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" --batch --skip-column-names \
  -e \"SELECT CONCAT('    target rows now: ', COUNT(*)) FROM ${target_db}.settings WHERE service NOT IN ('app', 'smtp')\"" 2>/dev/null

echo "done (platform settings intentionally not copied: a test stack never mails a real address)"
