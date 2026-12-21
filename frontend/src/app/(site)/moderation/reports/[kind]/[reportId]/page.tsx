import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { AiReviewCard } from "@/components/moderation/ai-review-card";
import { CaseHeader } from "@/components/moderation/case-header";
import { NotesFeed } from "@/components/moderation/notes-feed";
import { ReportCaseActions } from "@/components/moderation/report-case-actions";
import { ReportSummary } from "@/components/moderation/report-summary";
import { ReviewTimeline } from "@/components/moderation/review-timeline";
import { Badge } from "@/components/ui/badge";
import { StatusBadge } from "@/components/ui/status-badge";
import { getReportCase, type ReportRecord } from "@/lib/api/moderation";
import { getSessionClaims, readAccessToken } from "@/lib/auth/session";
import { formatDate } from "@/lib/format";
import { t, type MessagePath } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";
import { AI_STATUS, MODERATION_PRIORITY, REPORT_STATUS } from "@/lib/status";

type Kind = "content" | "copyright" | "error";
type Props = { params: Promise<{ kind: string; reportId: string }> };

const KIND_LABEL: Record<Kind, MessagePath> = {
  content: "moderation.reportKinds.content",
  copyright: "moderation.reportKinds.copyright",
  error: "moderation.reportKinds.error",
};

function isKind(value: string): value is Kind {
  return value === "content" || value === "copyright" || value === "error";
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { reportId, kind } = await params;
  return noIndexMetadata(
    `${t("moderation.reportsTitle")} #${reportId}`,
    t("moderation.reportsDescription"),
    `/moderation/reports/${kind}/${reportId}`,
  );
}

/**
 * One report as a case: what was reported, the report's own facts, the AI triage, the review
 * timeline, the notes and the triage actions.
 *
 * The page used to render `Object.entries(report)` — every column as a raw key/value row — and
 * coloured the priority badge by `priority` while printing `ai_status` inside it (ADR-141).
 */
export default async function ReportCasePage({ params }: Props) {
  const { kind, reportId } = await params;
  if (!isKind(kind)) notFound();
  const id = Number.parseInt(reportId, 10);
  if (!Number.isFinite(id) || id <= 0) notFound();

  const token = await readAccessToken();
  const context = token ? await getReportCase(token, kind, id) : null;
  if (!context) notFound();

  const claims = await getSessionClaims();
  const report = context.report as unknown as ReportRecord;
  const reviews = context.reviews ?? [];
  const notes = context.notes ?? [];
  const latest = context.review ?? reviews[0] ?? null;
  const kindLabel = t(KIND_LABEL[kind]);
  const assignedToId = context.case.assigned_to_id ?? null;

  return (
    <section className="flex flex-col gap-(--density-section)">
      <CaseHeader
        breadcrumb={[
          { label: t("moderation.title"), href: "/moderation" },
          { label: kindLabel, href: `/moderation/reports/${kind}` },
          { label: `#${id}` },
        ]}
        title={`${kindLabel} #${id}`}
        description={kind === "copyright" ? t("moderation.copyrightManual") : null}
        badges={
          <>
            <StatusBadge value={String(report.status ?? "open")} map={REPORT_STATUS} />
            {report.priority === "high" ? (
              <StatusBadge value={report.priority} map={MODERATION_PRIORITY} />
            ) : null}
            <StatusBadge value={context.case.ai_status} map={AI_STATUS} />
            {assignedToId ? (
              <Badge variant="outline">
                {t("moderation.claimedBy")} #{assignedToId}
              </Badge>
            ) : (
              <Badge variant="outline">{t("moderation.assignedUnassigned")}</Badge>
            )}
          </>
        }
        meta={
          <span>
            {t("moderation.reporter")}:{" "}
            {report.reporter_id ? (
              <Link
                href={`/moderation/users/${report.reporter_id}`}
                className="hover:text-primary hover:underline"
              >
                #{report.reporter_id}
              </Link>
            ) : (
              t("moderation.anonymousReporter")
            )}
            {" · "}
            {formatDate(String(report.created_at ?? ""))}
          </span>
        }
      />

      <div className="grid gap-4 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <div className="flex flex-col gap-4">
          <ReportSummary kind={kind} report={report} redacted={context.redacted} />

          <div className="flex flex-col gap-2">
            <h2 className="font-heading text-sm font-medium">{t("moderation.reportTriage")}</h2>
            <AiReviewCard review={latest} />
          </div>

          <div className="flex flex-col gap-2">
            <h2 className="font-heading text-sm font-medium">{t("moderation.reviewTimeline")}</h2>
            <ReviewTimeline reviews={reviews} />
          </div>
        </div>

        <aside className="flex flex-col gap-4">
          <ReportCaseActions
            kind={kind}
            reportId={id}
            status={String(report.status ?? "open")}
            assignedToId={assignedToId}
            userId={claims.userId}
            resolutionNote={report.resolution_note ?? null}
          />

          <section
            aria-labelledby="moderation-report-notes-title"
            className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)"
          >
            <h2 id="moderation-report-notes-title" className="font-heading text-sm font-medium">
              {t("moderation.notes")}
            </h2>
            <NotesFeed notes={notes} />
          </section>

          <Link
            href={`/moderation/reports/${kind}`}
            className="text-xs text-muted-foreground hover:text-primary"
          >
            ← {kindLabel}
          </Link>
        </aside>
      </div>
    </section>
  );
}
