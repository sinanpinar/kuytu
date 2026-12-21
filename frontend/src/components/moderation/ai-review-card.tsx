import { Badge } from "@/components/ui/badge";
import { StatusBadge } from "@/components/ui/status-badge";
import type { ReviewRecord } from "@/lib/api/moderation";
import { formatDate, formatDateTime } from "@/lib/format";
import { t } from "@/lib/i18n";
import { CHECK_RESULT, MODERATION_PRIORITY, REVIEW_DECISION } from "@/lib/status";

/** Severity words for a review reason — `service::review::SEVERITIES`. */
const SEVERITY_LABEL: Record<
  string,
  | "moderation.severities.info"
  | "moderation.severities.low"
  | "moderation.severities.medium"
  | "moderation.severities.high"
> = {
  info: "moderation.severities.info",
  low: "moderation.severities.low",
  medium: "moderation.severities.medium",
  high: "moderation.severities.high",
};

/** One AI/human review: decision, confidence, checks, evidence and the uncertainty reason. */
export function AiReviewCard({ review }: { review: ReviewRecord | null }) {
  if (!review) {
    return <p className="text-sm text-muted-foreground">{t("moderation.noReview")}</p>;
  }

  const forcedFlags = review.forced_flags ?? [];
  const checks = review.checks ?? [];
  const reasons = review.reasons ?? [];
  const forced = forcedFlags.length > 0;

  return (
    <article className="flex flex-col gap-4 rounded-xl border border-border p-(--density-inset)">
      <header className="flex flex-wrap items-center gap-2">
        <StatusBadge value={review.decision} map={REVIEW_DECISION} />
        {forced ? <Badge variant="destructive">{forcedFlags.join(", ")}</Badge> : null}
        <StatusBadge value={review.priority} map={MODERATION_PRIORITY} />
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
      </header>

      {review.summary ? <p className="text-sm">{review.summary}</p> : null}

      {checks.length > 0 ? (
        <div className="flex flex-col gap-1">
          <h4 className="font-heading text-sm font-medium">{t("moderation.checks")}</h4>
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead>
                <tr className="text-left text-xs text-muted-foreground">
                  <th className="py-1 pr-3">{t("moderation.checkColumns.name")}</th>
                  <th className="py-1 pr-3">{t("moderation.checkColumns.result")}</th>
                  <th className="py-1">{t("moderation.checkColumns.detail")}</th>
                </tr>
              </thead>
              <tbody>
                {checks.map((check, index) => {
                  const result = String(check.result ?? "unknown");
                  return (
                    <tr key={`${review.id}-check-${index}`} className="border-t border-border">
                      <td className="py-1 pr-3 font-mono text-xs">{String(check.name ?? "")}</td>
                      <td className="py-1 pr-3">
                        <StatusBadge value={result} map={CHECK_RESULT} />
                      </td>
                      <td className="py-1 text-xs text-muted-foreground">
                        {String(check.detail ?? "")}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>
      ) : null}

      {reasons.length > 0 ? (
        <div className="flex flex-col gap-2">
          <h4 className="font-heading text-sm font-medium">{t("moderation.reasons")}</h4>
          <ul className="flex flex-col gap-2">
            {reasons.map((reason, index) => {
              const severity = String(reason.severity ?? "");
              const severityKey = SEVERITY_LABEL[severity];
              return (
                <li
                  key={`${review.id}-reason-${index}`}
                  className="rounded-lg border border-border p-2 text-sm"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge variant="outline">{String(reason.code ?? "")}</Badge>
                    <span className="text-xs text-muted-foreground">
                      {severityKey ? t(severityKey) : severity}
                    </span>
                  </div>
                  {reason.evidence_excerpt ? (
                    <blockquote className="mt-2 border-l-2 border-border pl-2 text-xs italic text-muted-foreground">
                      {String(reason.evidence_excerpt)}
                    </blockquote>
                  ) : null}
                </li>
              );
            })}
          </ul>
        </div>
      ) : null}

      {review.uncertainty_reason ? (
        <div className="rounded-lg border border-destructive/40 bg-destructive/5 p-3">
          <h4 className="font-heading text-sm font-medium text-destructive">
            {t("moderation.aiCouldNotDecide")}
          </h4>
          <p className="mt-1 text-sm">{review.uncertainty_reason}</p>
        </div>
      ) : null}

      {review.error_detail ? (
        <p className="rounded-lg bg-muted p-2 font-mono text-xs">{review.error_detail}</p>
      ) : null}
    </article>
  );
}
