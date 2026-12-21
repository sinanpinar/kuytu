import Link from "next/link";
import type { ReactNode } from "react";

import type { ReportRecord } from "@/lib/api/moderation";
import { formatDate, formatDateTime } from "@/lib/format";
import { t } from "@/lib/i18n";

type Kind = "content" | "copyright" | "error";

type Props = {
  kind: Kind;
  report: ReportRecord;
  /** A service-key read of a copyright notice replaces the reporter's identity with `null`. */
  redacted?: boolean;
};

/** One labelled row of the report's fact list; `null` children render nothing. */
function Field({ label, children }: { label: string; children: ReactNode }) {
  if (children === null || children === undefined || children === "") return null;
  return (
    <div className="flex flex-col gap-0.5 border-t border-border py-1.5 first:border-t-0 first:pt-0">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="text-sm break-words whitespace-pre-wrap">{children}</dd>
    </div>
  );
}

function targetHref(kind: Kind, report: ReportRecord): { label: string; href: string } | null {
  const storyId = report.story_id ?? (report.target_type === "story" ? report.target_id : null);
  const chapterId =
    report.chapter_id ?? (report.target_type === "chapter" ? report.target_id : null);
  if (chapterId) {
    return {
      label: `${t("moderation.targetKinds.chapter")} #${chapterId}`,
      href: `/moderation/chapter/${chapterId}`,
    };
  }
  if (storyId) {
    return {
      label: `${t("moderation.targetKinds.story")} #${storyId}`,
      href: `/moderation/story/${storyId}`,
    };
  }
  if (kind !== "error" && report.target_type) {
    return {
      label: `${report.target_type} #${report.target_id}`,
      href: `/moderation/reports/${kind}`,
    };
  }
  return null;
}

/**
 * The report's own facts, by kind and by label.
 *
 * The case page used to render `Object.entries(report)` — raw column names, raw timestamps and a
 * `—` for every null. The three kinds carry different fields, so this reads the ones the kind
 * actually has and gives each a sentence; the raw dump is gone (ADR-141).
 */
export function ReportSummary({ kind, report, redacted = false }: Props) {
  const target = targetHref(kind, report);
  const reporter = report.reporter_id
    ? `#${report.reporter_id}`
    : t("moderation.anonymousReporter");
  const handledBy = report.handled_by_id ?? report.resolved_by_id ?? null;

  return (
    <section
      aria-labelledby="moderation-report-summary-title"
      className="flex flex-col gap-(--density-stack) rounded-xl border border-border p-(--density-inset)"
    >
      <h3 id="moderation-report-summary-title" className="font-heading text-sm font-medium">
        {t("moderation.reportFields.title")}
      </h3>

      <dl className="flex flex-col">
        {kind === "content" ? (
          <>
            <Field label={t("moderation.reportFields.policyClause")}>{report.policy_clause}</Field>
            <Field label={t("moderation.reportFields.reportReason")}>{report.reason}</Field>
          </>
        ) : null}

        {kind === "copyright" ? (
          <>
            <Field label={t("moderation.reportFields.fullName")}>{report.full_name}</Field>
            <Field label={t("moderation.reportFields.contactEmail")}>
              {report.contact_email ? (
                <span className="break-all">{report.contact_email}</span>
              ) : null}
            </Field>
            <Field label={t("moderation.reportFields.copyrightWork")}>
              {report.copyright_work}
            </Field>
            <Field label={t("moderation.reportFields.description")}>{report.description}</Field>
            <Field label={t("moderation.reportFields.goodFaith")}>
              {report.good_faith_statement}
            </Field>
            <Field label={t("moderation.reportFields.signature")}>{report.signature}</Field>
          </>
        ) : null}

        {kind === "error" ? (
          <>
            <Field label={t("moderation.reportFields.reportType")}>{report.report_type}</Field>
            <Field label={t("moderation.reportFields.description")}>{report.description}</Field>
          </>
        ) : null}

        <Field label={t("moderation.reportFields.reporter")}>{reporter}</Field>
        <Field label={t("moderation.target")}>
          {target ? (
            <Link href={target.href} className="text-primary underline underline-offset-4">
              {target.label}
            </Link>
          ) : null}
        </Field>
        <Field label={t("moderation.reportFields.filedAt")}>
          <time dateTime={report.created_at} title={formatDateTime(report.created_at)}>
            {formatDate(report.created_at)}
          </time>
        </Field>
        <Field label={t("moderation.reportFields.resolvedAt")}>
          {report.resolved_at ? (
            <time dateTime={report.resolved_at} title={formatDateTime(report.resolved_at)}>
              {formatDate(report.resolved_at)}
            </time>
          ) : null}
        </Field>
        <Field label={t("moderation.reportFields.handledBy")}>
          {handledBy ? `#${handledBy}` : null}
        </Field>
        <Field label={t("moderation.reportFields.resolution")}>{report.resolution_note}</Field>
      </dl>

      {redacted ? (
        <p className="text-xs text-muted-foreground">{t("moderation.reportFields.redacted")}</p>
      ) : null}
    </section>
  );
}
