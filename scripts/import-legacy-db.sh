#!/usr/bin/env bash
# =============================================================================
# Kuytu — move an Alembic-built database onto the Rust (sqlx) schema.
#
# Why a script: the sqlx baseline contains no `DROP TABLE` on purpose, so it refuses a database
# that already holds tables. There is no in-place upgrade from the Alembic lineage (ADR-043's
# squash cannot be bridged; ADR-069 repeats it). The only honest path is
#
#     fresh schema  +  the old rows  =  the new database
#
# and it never destroys anything before a verified replacement exists. Two phases, the second
# one opt-in:
#
#   prepare (default)
#     1. a full logical backup of the live database (scripts/backup-db.sh)
#     2. a data-only dump of every table except `alembic_version`
#     3. a staging database `$DB_NAME__migrated` with the sqlx baseline applied
#     4. the old rows imported into it
#     5. per-table row counts compared, `_sqlx_migrations` must read success = 1
#     → the live database is untouched; the staging database is a verified copy.
#
#   --apply
#     6. the API and the worker are stopped (they would write during the swap)
#     7. the live database is recreated and filled from the verified copy
#     8. the staging database stays in place as a rollback point
#
# Usage:
#   scripts/import-legacy-db.sh                 # prepare and verify only
#   scripts/import-legacy-db.sh --apply         # ... then swap
#   scripts/import-legacy-db.sh --drop-staging  # remove <db>__migrated afterwards
#
# Exit codes: 0 success, 1 a step failed, 2 misuse, 3 verification mismatch.
# =============================================================================
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

apply=0
drop_staging=0
while [ $# -gt 0 ]; do
  case "$1" in
    --apply) apply=1 ;;
    --drop-staging) drop_staging=1 ;;
    -h | --help) sed -n '2,32p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
  shift
done

env_value() { grep -E "^$1=" .env | head -1 | cut -d= -f2-; }

db="$(env_value DB_NAME)"
if [ -z "$db" ]; then
  echo "DB_NAME is missing from .env" >&2
  exit 2
fi
staging="${db}__migrated"
service="mysql"
work_dir="$(mktemp -d)"

cleanup() { rm -rf "$work_dir"; }
trap cleanup EXIT

# Every statement runs inside the MySQL container, so the root password is expanded there and
# never appears on the host's command line.
mysql_exec() {
  docker compose exec -T "$service" sh -c \
    "mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" $*"
}

query() {
  docker compose exec -T "$service" sh -c \
    "mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" --batch --skip-column-names -e \"$1\""
}

container_ready="$(docker compose ps -q "$service" 2>/dev/null || true)"
if [ -z "$container_ready" ]; then
  echo "the '$service' service is not running; start it with 'docker compose up -d mysql redis'" >&2
  exit 1
fi

echo "==> source:  $db (alembic $(query "SELECT version_num FROM ${db}.alembic_version" | tail -1))"
echo "==> staging: $staging"

if [ "$drop_staging" = "1" ]; then
  mysql_exec "-e \"DROP DATABASE IF EXISTS \\\`${staging}\\\`\""
  echo "    dropped ${staging}"
  exit 0
fi

source_tables="$(query "SELECT table_name FROM information_schema.tables WHERE table_schema='${db}' AND table_name<>'alembic_version' ORDER BY table_name")"
if [ -z "$source_tables" ]; then
  echo "the source database has no tables" >&2
  exit 1
fi
echo "    $(echo "$source_tables" | wc -l) table(s) to move"

echo "==> phase 1/5: backup of the live database"
scripts/backup-db.sh

echo "==> phase 2/5: data-only dump"
# `--no-create-info` keeps the schema out; `--complete-insert` names every column, so a column
# order difference cannot shift values silently; `--ignore-table` drops the Alembic sentinel.
if ! docker compose exec -T "$service" sh -c \
  'exec mysqldump -uroot -p"$MYSQL_ROOT_PASSWORD" --no-create-info --complete-insert \
     --single-transaction --quick --skip-triggers --skip-comments \
     --ignore-table="$MYSQL_DATABASE.alembic_version" "$MYSQL_DATABASE"' \
  > "$work_dir/data.sql"; then
  echo "the data-only dump failed" >&2
  exit 1
fi
if ! grep -q '^INSERT INTO' "$work_dir/data.sql"; then
  echo "the data-only dump contains no INSERT statement" >&2
  exit 1
fi
# mysqldump writes `SET` statements and FK toggles of its own; only the INSERTs are replayed,
# under an explicit FOREIGN_KEY_CHECKS=0, because the keys are RESTRICT nearly everywhere and
# rows arrive alphabetically (settings before users, for instance).
grep -E '^INSERT INTO' "$work_dir/data.sql" > "$work_dir/inserts.sql"
echo "    $(wc -l < "$work_dir/inserts.sql") INSERT statement(s)"

echo "==> phase 3/5: staging database with the sqlx baseline"
mysql_exec "-e \"DROP DATABASE IF EXISTS \\\`${staging}\\\`; CREATE DATABASE \\\`${staging}\\\` CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci\""
# The MySQL image grants the application user privileges on `$MYSQL_DATABASE` only, so the
# staging database needs the same grant before the migration can run against it.
db_user="$(env_value DB_USER)"
if [ -n "$db_user" ]; then
  mysql_exec "-e \"GRANT ALL PRIVILEGES ON \\\`${staging}\\\`.* TO '${db_user}'@'%'\""
fi
docker compose run --rm -T --no-deps -e DB_NAME="$staging" --entrypoint kuytu-admin api migrate

echo "==> phase 4/5: importing the old rows"
# The baseline seeds the reference data (categories, tags, plans, ad slots, AI price tiers) so a
# brand-new database is usable. When importing an existing database those seeds must go: the
# operator's rows are the source of truth, and they carry the same primary keys, so an INSERT
# would collide with 'Duplicate entry'. `DELETE` rather than `TRUNCATE`, because MySQL refuses
# TRUNCATE on a table another table references. Nothing can be lost: the child tables are still
# empty on a freshly migrated schema.
seeded_tables="ad_placements ai_story_generation_prices categories subscription_plans tags"
for table in $seeded_tables; do
  mysql_exec "${staging} -e \"DELETE FROM \\\`${table}\\\`\""
done
echo "    cleared the baseline seed rows from: ${seeded_tables}"
{
  echo "SET FOREIGN_KEY_CHECKS=0;"
  cat "$work_dir/inserts.sql"
  echo "SET FOREIGN_KEY_CHECKS=1;"
} > "$work_dir/restore.sql"
if ! docker compose exec -T "$service" sh -c \
  "mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" ${staging}" < "$work_dir/restore.sql"; then
  echo "the import failed; the live database is untouched" >&2
  exit 1
fi

echo "==> phase 5/5: verification"
mismatch=0
printf '    %-28s %8s %8s\n' table source staging
for table in $source_tables; do
  before="$(query "SELECT COUNT(*) FROM ${db}.${table}" | tail -1)"
  after="$(query "SELECT COUNT(*) FROM ${staging}.${table}" | tail -1)"
  if [ "$before" != "$after" ]; then
    printf '    %-28s %8s %8s  MISMATCH\n' "$table" "$before" "$after"
    mismatch=1
  fi
done
if [ "$mismatch" != "0" ]; then
  echo "row counts differ; the live database is untouched. Inspect ${staging}." >&2
  exit 3
fi

history="$(query "SELECT CONCAT(version, ' ', success) FROM ${staging}._sqlx_migrations" | tail -1)"
echo "    _sqlx_migrations: ${history:-<empty>}"
if [ "${history##* }" != "1" ]; then
  echo "the staging database does not record a successful migration" >&2
  exit 3
fi
if [ "$(query "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema='${staging}' AND table_name='alembic_version'" | tail -1)" != "0" ]; then
  echo "the staging database still carries alembic_version" >&2
  exit 3
fi
echo "    verified: $(echo "$source_tables" | wc -l) table(s) match and the sqlx history is clean"


if [ "$apply" != "1" ]; then
  cat <<EOF

The verified copy is ready: ${staging}
Nothing in ${db} was changed.

Swap (stops the API and the worker, recreates ${db} from the copy, leaves ${staging} as a
rollback point):

    scripts/import-legacy-db.sh --apply

Roll back at any point from the dump taken in phase 1:

    ls -t backups/db/*.sql.gz | head -1
    gunzip -c <that file> | docker compose exec -T mysql \\
        sh -c 'mysql -uroot -p"\$MYSQL_ROOT_PASSWORD" "\$MYSQL_DATABASE"'
EOF
  exit 0
fi

echo "==> applying: stopping the writers"
docker compose stop api worker

echo "==> applying: recreating ${db} from the verified copy"
mysql_exec "-e \"DROP DATABASE IF EXISTS \\\`${db}\\\`; CREATE DATABASE \\\`${db}\\\` CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci\""
# The copy is still in ${staging}, so a failure here is recoverable twice over: from the dump
# taken in phase 1, or by repeating this copy.
if ! docker compose exec -T "$service" sh -c \
  "exec mysqldump -uroot -p\"\$MYSQL_ROOT_PASSWORD\" --single-transaction --routines --triggers \
     --set-gtid-purged=OFF ${staging}" \
  | docker compose exec -T "$service" sh -c \
    "exec mysql -uroot -p\"\$MYSQL_ROOT_PASSWORD\" ${db}"; then
  echo "the copy failed; restore from the phase-1 dump, ${staging} is still intact" >&2
  exit 1
fi

final="$(query "SELECT CONCAT(version, ' ', success) FROM ${db}._sqlx_migrations" | tail -1)"
users="$(query "SELECT COUNT(*) FROM ${db}.users" | tail -1)"
echo "    ${db}: _sqlx_migrations = ${final}, users = ${users}"
if [ "${final##* }" != "1" ]; then
  echo "the swapped database does not record a successful migration" >&2
  exit 3
fi

echo "==> applying: starting the stack"
docker compose up -d api worker
sleep 10
docker compose ps --format '{{.Service}}\t{{.Status}}'

echo "==> done"
echo "    ${staging} is a rollback point; drop it with 'scripts/import-legacy-db.sh --drop-staging'"

