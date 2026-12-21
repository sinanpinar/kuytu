import { Badge } from "@/components/ui/badge";
import { StatusBadge } from "@/components/ui/status-badge";
import type { ReviewRecord } from "@/lib/api/moderation";
import { formatDate, formatDateTime } from "@/lib/format";
import { t } from "@/lib/i18n";
import { MODERATION_PRIORITY, REVIEW_DECISION, REVIEW_SOURCE } from "@/lib/status";

/**
 * Every review recorded for a case, newest first.
 *
 * The three case pages carried their own copy of a two-line list that printed `decision` and
 * `source` as raw enums. This is the one list: the decision and the source go through their maps,
 * and the DTO's other fields (`effective_decision`, `automated`, `forced`, `applied`, `summary`)
 * are shown instead of being dropped (ADR-141).
 */
export function ReviewTimeline({ reviews }: { reviews: ReviewRecord[] }) {
  if (reviews.length === 0) {
    return <p className="text-sm text-muted-foreground">{t("moderation.noReview")}</p>;
  }

  return (
    <ol className="divide-y divide-border overflow-hidden rounded-xl border border-border">
      {reviews.map((review) => {
        const flags = review.forced_flags ?? [];
        const differs =
          Boolean(review.effective_decision) && review.effective_decision !== review.decision;
        return (
          <li
            key={review.id}
            className="flex flex-col gap-1.5 px-(--density-inset) py-(--density-gap)"
          >
            <div className="flex flex-wrap items-center gap-2">
              <StatusBadge value={review.decision} map={REVIEW_DECISION} />
              <StatusBadge value={review.source} map={REVIEW_SOURCE} />
              {review.priority === "high" ? (
                <StatusBadge value="high" map={MODERATION_PRIORITY} />
              ) : null}
              {review.automated ? (
                <Badge variant="outline">{t("moderation.automated")}</Badge>
              ) : null}
              {review.applied ? <Badge variant="secondary">{t("moderation.applied")}</Badge> : null}
              {review.forced ? (
                <Badge variant="destructive" title={flags.join(", ") || undefined}>
                  {t("moderation.forced")}
                </Badge>
              ) : null}
              {review.confidence != null ? (
                <span className="text-xs text-muted-foreground">
                  {t("moderation.confidence")}: {Math.round(review.confidence * 100)}%
                </span>
              ) : null}
              <time
                dateTime={review.created_at}
                title={formatDateTime(review.created_at)}
                className="ml-auto text-xs text-muted-foreground"
              >
                {formatDate(review.created_at)}
              </time>
            </div>

            {differs ? (
              <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                <span>{t("moderation.effectiveDecision")}:</span>
                <StatusBadge value={review.effective_decision ?? ""} map={REVIEW_DECISION} />
              </div>
            ) : null}

            {review.summary ? <p className="text-sm">{review.summary}</p> : null}

            {review.uncertainty_reason ? (
              <p className="text-xs text-destructive">{review.uncertainty_reason}</p>
            ) : null}
          </li>
        );
      })}
    </ol>
  );
}
