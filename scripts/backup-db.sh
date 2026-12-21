#!/usr/bin/env bash
# =============================================================================
# Kuytu — consistent MySQL dump of the running stack.
#
# The data lives in a named Docker volume, so "copy the volume" is the wrong tool: it can
# capture InnoDB mid-write. `mysqldump --single-transaction` takes a repeatable-read snapshot
# instead, which is safe while the API and worker keep running.
#
# What it writes:  backups/db/kuytu-YYYYmmdd-HHMMSS.sql.gz   (git-ignored)
# What it keeps:   the newest $RETENTION_DAYS dumps, older ones are deleted
#
# Usage:
#   scripts/backup-db.sh                 # dump the `mysql` service of this directory's project
#   scripts/backup-db.sh --project x --service db
#   RETENTION_DAYS=14 scripts/backup-db.sh
#
# Exit codes: 0 success, 1 a step failed, 2 misuse.
#
# Restore (the only supported way back):
#   gunzip -c backups/db/<file>.sql.gz | docker compose exec -T mysql \
#       sh -c 'mysql -uroot -p"$MYSQL_ROOT_PASSWORD" "$MYSQL_DATABASE"'
# =============================================================================
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

project="${COMPOSE_PROJECT_NAME:-}"
service="mysql"
retention="${RETENTION_DAYS:-7}"
target_dir="backups/db"

while [ $# -gt 0 ]; do
  case "$1" in
    --project) project="${2:-}"; shift 2 ;;
    --service) service="${2:-}"; shift 2 ;;
    --retention-days) retention="${2:-}"; shift 2 ;;
    -h | --help) sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

compose=(docker compose)
if [ -n "$project" ]; then
  compose+=(-p "$project")
fi

container="$("${compose[@]}" ps -q "$service" 2>/dev/null || true)"
if [ -z "$container" ]; then
  echo "the '$service' service is not running (start the stack first)" >&2
  exit 1
fi

mkdir -p "$target_dir"
stamp="$(date -u +%Y%m%d-%H%M%S)"
file="${target_dir}/kuytu-${stamp}.sql.gz"

echo "==> dumping $service → $file"
# `$MYSQL_DATABASE` / `$MYSQL_ROOT_PASSWORD` are expanded inside the container, so no
# credential ever appears in the host's process list or in this script.
if ! "${compose[@]}" exec -T "$service" sh -c \
  'exec mysqldump -uroot -p"$MYSQL_ROOT_PASSWORD" --single-transaction --quick \
     --routines --triggers --events --set-gtid-purged=OFF "$MYSQL_DATABASE"' \
  | gzip -6 > "$file"; then
  rm -f "$file"
  echo "mysqldump failed; nothing was written" >&2
  exit 1
fi

# A gzip stream that ends cleanly proves the dump was not truncated by a killed pipe.
if ! gzip -t "$file" 2>/dev/null; then
  echo "the dump is not a complete gzip stream; removing it" >&2
  rm -f "$file"
  exit 1
fi

size="$(du -h "$file" | cut -f1)"
echo "    wrote $size"

echo "==> pruning dumps older than ${retention} day(s)"
# `-mtime +N` keeps today's; a dump is only useful if it is readable, so the pruned set is
# reported rather than silently removed.
mapfile -t stale < <(find "$target_dir" -maxdepth 1 -name 'kuytu-*.sql.gz' -mtime "+${retention}" -print)
if [ "${#stale[@]}" -gt 0 ]; then
  printf '    removing %s\n' "${stale[@]}"
  rm -f "${stale[@]}"
else
  echo "    nothing to prune"
fi

echo "done"
