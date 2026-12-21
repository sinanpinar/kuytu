#!/usr/bin/env bash
#
# Recompute `stories.word_count` for every story.
#
# The column is denormalised — it is the sum over the story's chapters — so it can drift if a write
# path ever forgets to recompute it. This is the repair tool: it recalculates from the chapters and
# reports what it changed. Safe to run repeatedly; it is idempotent and never touches the chapters.
#
# Usage:
#   scripts/recompute-word-counts.sh            # report only (dry run)
#   scripts/recompute-word-counts.sh --apply    # write the corrected totals
#
# The rule matches `app/services/word_count.py`: a published story counts only its published
# chapters, everything else counts every live chapter. Keep the two in step.
set -euo pipefail

cd "$(dirname "$0")/.."

APPLY=0
if [ "${1:-}" = "--apply" ]; then
  APPLY=1
elif [ -n "${1:-}" ]; then
  echo "usage: $0 [--apply]" >&2
  exit 2
fi

# shellcheck disable=SC1091
set -a
. ./.env
set +a

run_sql() {
  docker compose exec -T -e "MYSQL_PWD=${DB_PASSWORD}" mysql \
    mysql -u"${DB_USER}" "${DB_NAME}" -N -B -e "$1"
}

# The expression that mirrors the service rule. Written once so the report and the update cannot
# disagree about what "correct" means.
CORRECT_TOTAL="SUM(CASE WHEN s.status = 'published' THEN
                        CASE WHEN c.status = 'published' THEN c.word_count ELSE 0 END
                      ELSE c.word_count END)"

# `stored` is a reserved word in MySQL 8 (generated columns), hence the underscore suffixes.
DRIFT_QUERY=$(cat <<SQL
SELECT s.id,
       s.status,
       s.word_count                                   AS stored_total,
       COALESCE(${CORRECT_TOTAL}, 0)                  AS computed_total
FROM stories s
LEFT JOIN chapters c ON c.story_id = s.id AND c.deleted_at IS NULL
WHERE s.deleted_at IS NULL
GROUP BY s.id, s.status, s.word_count
HAVING stored_total <> computed_total
ORDER BY s.id
SQL
)

mapfile -t DRIFT < <(run_sql "$DRIFT_QUERY")

if [ "${#DRIFT[@]}" -eq 0 ]; then
  echo "word_count: every story matches its chapters, nothing to do"
  exit 0
fi

printf '%-8s %-18s %-8s %-8s\n' id status stored computed
printf '%s\n' "${DRIFT[@]}" | awk -F'\t' '{printf "%-8s %-18s %-8s %-8s\n", $1, $2, $3, $4}'
echo "word_count: ${#DRIFT[@]} story/stories differ from their chapters"

if [ "$APPLY" -eq 0 ]; then
  echo "dry run — re-run with --apply to write the corrected totals"
  exit 0
fi

# A single UPDATE keeps the repair atomic and independent of the report's formatting. The derived
# table re-joins `stories` (its own scope) because the rule reads the *story* status.
run_sql "$(cat <<SQL
UPDATE stories s
JOIN (
  SELECT c.story_id,
         ${CORRECT_TOTAL} AS correct_total
  FROM chapters c
  JOIN stories s ON s.id = c.story_id
  WHERE c.deleted_at IS NULL AND s.deleted_at IS NULL
  GROUP BY c.story_id
) sums ON sums.story_id = s.id
SET s.word_count = sums.correct_total
WHERE s.deleted_at IS NULL AND s.word_count <> sums.correct_total
SQL
)"

# The cached payloads embed the old totals, so they have to go or readers keep the stale number
# for the rest of the TTL.
docker compose exec -T redis redis-cli --scan --pattern 'stories:detail:*' \
  | xargs -r -n 100 docker compose exec -T redis redis-cli DEL > /dev/null 2>&1 || true
docker compose exec -T redis redis-cli --scan --pattern 'stories:list:*' \
  | xargs -r -n 100 docker compose exec -T redis redis-cli DEL > /dev/null 2>&1 || true

echo "word_count: corrected ${#DRIFT[@]} story/stories and dropped the story caches"
