import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { EmptyState } from "@/components/feedback/empty-state";
import { FilterChip } from "@/components/moderation/filter-chip";
import { ReportActions } from "@/components/moderation/report-actions";
import { SectionCard } from "@/components/ui/section-card";
import { StatusBadge } from "@/components/ui/status-badge";
import { getContentReports, getCopyrightReports, getErrorReports } from "@/lib/api/moderation";
import { readAccessToken } from "@/lib/auth/session";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { Pager } from "@/components/pagination/pager";
import { buildQueryString, parseSkip } from "@/lib/search-params";
import { noIndexMetadata } from "@/lib/seo";
import {
  AI_STATUS,
  MODERATION_PRIORITY,
  REPORT_STATUS,
  REVIEW_DECISION,
  presentStatus,
} from "@/lib/status";

/** The page size this list asks for; the pager and `parseSkip` must agree on it (ADR-114). */
const REPORTS_PAGE_SIZE = 50;

type Kind = "content" | "copyright" | "error";

const TITLES: Record<Kind, string> = {
  content: t("moderation.contentReports"),
  copyright: t("moderation.copyrightReports"),
  error: t("moderation.errorReports"),
};

/**
 * The lifecycle statuses each kind accepts.
 *
 * Not one shared list: `Approve` validates per kind (`CONTENT_STATUSES`, `COPYRIGHT_STATUSES`,
 * `ERROR_STATUSES` in `service::moderation`), so a chip for a value the kind refuses would answer
 * `422` to the operator who clicked it.
 */
const STATUSES: Record<Kind, readonly string[]> = {
  content: ["open", "reviewing", "resolved", "dismissed"],
  copyright: ["open", "reviewing", "takedown", "dismissed"],
  error: ["open", "fixed", "dismissed"],
};

/** The case-state tabs. `all` clears the filter; `auto_decided` is the two automated outcomes. */
const AI_TABS = [
  { value: undefined, label: t("moderation.tabAll") },
  { value: "unreviewed", label: t("moderation.aiUnreviewed") },
  { value: "needs_human", label: t("moderation.tabNeedsHuman") },
  { value: "auto_decided", label: t("moderation.tabAutoDecided") },
  { value: "error", label: t("moderation.tabErrors") },
  { value: "human_resolved", label: t("moderation.aiHumanResolved") },
] as const;

type Props = {
  params: Promise<{ kind: string }>;
  searchParams: Promise<{
    status?: string;
    ai_status?: string;
    priority?: string;
    assigned_to?: string;
    chapter_id?: string;
    sort?: string;
    skip?: string;
  }>;
};

function isKind(value: string): value is Kind {
  return value === "content" || value === "copyright" || value === "error";
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { kind } = await params;
  const title = isKind(kind) ? TITLES[kind] : t("moderation.reportsTitle");
  return noIndexMetadata(title, t("moderation.reportsDescription"), `/moderation/reports/${kind}`);
}

export default async function ReportsPage({ params, searchParams }: Props) {
  const { kind } = await params;
  const raw = await searchParams;
  if (!isKind(kind)) notFound();

  const token = await readAccessToken();
  const skip = parseSkip(raw, REPORTS_PAGE_SIZE);
  const chapterId = raw.chapter_id ? Number.parseInt(raw.chapter_id, 10) : undefined;
  const filters = {
    aiStatus: raw.ai_status,
    priority: raw.priority,
    assignedTo: raw.assigned_to,
    chapterId: Number.isFinite(chapterId) ? chapterId : undefined,
    sort: raw.sort,
  };
  const status = raw.status;

  const empty = { reports: [], total: null };
  const page =
    kind === "content"
      ? await (token
          ? getContentReports(token, status, skip, filters, REPORTS_PAGE_SIZE)
          : Promise.resolve(empty))
      : kind === "copyright"
        ? await (token
            ? getCopyrightReports(token, status, skip, filters, REPORTS_PAGE_SIZE)
            : Promise.resolve(empty))
        : await (token
            ? getErrorReports(token, status, skip, filters, REPORTS_PAGE_SIZE)
            : Promise.resolve(empty));
  const reports = page.reports;

  const base = `/moderation/reports/${kind}`;
  const href = (overrides: Record<string, string | undefined>) =>
    `${base}${buildQueryString({
      status,
      ai_status: raw.ai_status,
      priority: raw.priority,
      assigned_to: raw.assigned_to,
      chapter_id: raw.chapter_id,
      sort: raw.sort,
      ...overrides,
    })}`;
  const clearHref = base;

  const activeFilters = [
    raw.status
      ? {
          key: "status",
          label: presentStatus(REPORT_STATUS, raw.status).label,
          href: href({ status: undefined }),
        }
      : null,
    raw.ai_status
      ? {
          key: "ai",
          label: AI_TABS.find((entry) => entry.value === raw.ai_status)?.label ?? raw.ai_status,
          href: href({ ai_status: undefined }),
        }
      : null,
    raw.assigned_to === "me"
      ? {
          key: "me",
          label: t("moderation.assignedMe"),
          href: href({ assigned_to: undefined }),
        }
      : null,
    raw.assigned_to === "unassigned"
      ? {
          key: "unassigned",
          label: t("moderation.assignedUnassigned"),
          href: href({ assigned_to: undefined }),
        }
      : null,
    raw.priority === "high"
      ? { key: "high", label: t("moderation.priorityHigh"), href: href({ priority: undefined }) }
      : null,
    raw.sort && raw.sort !== "newest"
      ? {
          key: "sort",
          label:
            raw.sort === "priority" ? t("moderation.sortPriority") : t("moderation.sortOldest"),
          href: href({ sort: undefined }),
        }
      : null,
  ].filter((entry): entry is { key: string; label: string; href: string } => entry !== null);
  const filtersActive = activeFilters.length > 0;

  return (
    <section className="flex flex-col gap-(--density-gap)">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h2 className="font-heading text-lg font-medium tracking-tight">{TITLES[kind]}</h2>
          <p className="text-sm text-muted-foreground">{t("moderation.reportsDescription")}</p>
          {kind === "copyright" ? (
            <p className="text-sm text-destructive">{t("moderation.copyrightManual")}</p>
          ) : null}
        </div>
        {filtersActive ? (
          <Link
            href={clearHref}
            className="text-xs text-primary underline underline-offset-4 hover:text-primary/80"
          >
            {t("moderation.clearFilters")}
          </Link>
        ) : null}
      </div>

      <SectionCard contentClassName="flex flex-col gap-(--density-gap)">
        <nav aria-label={t("moderation.status")} className="flex flex-wrap gap-1 text-xs">
          <FilterChip href={href({ status: undefined })} active={!raw.status}>
            {t("moderation.allStatuses")}
          </FilterChip>
          {STATUSES[kind].map((value) => (
            <FilterChip key={value} href={href({ status: value })} active={raw.status === value}>
              {presentStatus(REPORT_STATUS, value).label}
            </FilterChip>
          ))}
        </nav>

        <nav aria-label={t("moderation.caseTitle")} className="flex flex-wrap gap-1 text-xs">
          {AI_TABS.map((entry) => (
            <FilterChip
              key={entry.value ?? "all"}
              href={href({ ai_status: entry.value })}
              active={(raw.ai_status ?? undefined) === entry.value}
            >
              {entry.label}
            </FilterChip>
          ))}
        </nav>

        <div className="flex flex-wrap items-center gap-1.5 text-xs">
          <FilterChip
            href={href({ assigned_to: raw.assigned_to === "me" ? undefined : "me" })}
            active={raw.assigned_to === "me"}
          >
            {t("moderation.assignedMe")}
          </FilterChip>
          <FilterChip
            href={href({
              assigned_to: raw.assigned_to === "unassigned" ? undefined : "unassigned",
            })}
            active={raw.assigned_to === "unassigned"}
          >
            {t("moderation.assignedUnassigned")}
          </FilterChip>
          <span className="mx-2 h-4 w-px bg-border" />
          <FilterChip
            href={href({ priority: raw.priority === "high" ? undefined : "high" })}
            active={raw.priority === "high"}
            destructive
          >
            {t("moderation.priorityHigh")}
          </FilterChip>
          <span className="mx-2 h-4 w-px bg-border" />
          <FilterChip href={href({ sort: "newest" })} active={!raw.sort || raw.sort === "newest"}>
            {t("moderation.sortNewest")}
          </FilterChip>
          <FilterChip href={href({ sort: "oldest" })} active={raw.sort === "oldest"}>
            {t("moderation.sortOldest")}
          </FilterChip>
          <FilterChip href={href({ sort: "priority" })} active={raw.sort === "priority"}>
            {t("moderation.sortPriority")}
          </FilterChip>
        </div>

        {filtersActive ? (
          <div className="flex flex-wrap items-center gap-2 rounded-lg bg-muted/50 px-2.5 py-2 text-xs">
            <span className="text-muted-foreground">{t("moderation.filtersActive")}:</span>
            {activeFilters.map((filter) => (
              <Link
                key={filter.key}
                href={filter.href}
                aria-label={`${t("moderation.removeFilter")}: ${filter.label}`}
                className="inline-flex items-center gap-1 rounded-full border border-border bg-background px-2 py-0.5 text-foreground transition-colors hover:bg-muted"
              >
                {filter.label}
                <span aria-hidden="true">×</span>
              </Link>
            ))}
            <Link
              href={clearHref}
              className="font-medium text-primary underline underline-offset-4 hover:text-primary/80"
            >
              {t("moderation.clearFilters")}
            </Link>
          </div>
        ) : null}
      </SectionCard>

      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h3 className="font-heading text-base font-medium">{t("moderation.resultsTitle")}</h3>
        <span className="text-xs text-muted-foreground tabular-nums">
          {t("moderation.showing")} {page.total === 0 ? 0 : skip + 1}–{skip + reports.length}{" "}
          {t("moderation.of")} {page.total ?? "?"} {t("moderation.casesLabel")}
        </span>
      </div>

      {reports.length === 0 ? (
        filtersActive ? (
          <EmptyState
            title={t("moderation.noMatchTitle")}
            description={t("moderation.noMatchDescription")}
            action={{ label: t("moderation.clearFilters"), href: clearHref }}
          />
        ) : (
          <EmptyState
            title={t("moderation.reportsEmpty")}
            description={t("moderation.reportsEmptyDescription")}
          />
        )
      ) : (
        <ul className="flex flex-col gap-3">
          {reports.map((report) => (
            <li
              key={report.id}
              className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)"
            >
              <div className="flex flex-wrap items-center gap-2">
                <Link
                  href={`/moderation/reports/${kind}/${report.id}`}
                  className="font-mono text-xs text-muted-foreground hover:text-primary"
                >
                  #{report.id}
                </Link>
                <StatusBadge value={report.status} map={REPORT_STATUS} />
                {report.priority === "high" ? (
                  <StatusBadge value={report.priority} map={MODERATION_PRIORITY} />
                ) : null}
                <StatusBadge value={report.ai_status} map={AI_STATUS} />
                {report.latest_review ? (
                  <span className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
                    <StatusBadge value={report.latest_review.decision} map={REVIEW_DECISION} />
                    {report.latest_review.confidence != null ? (
                      <span className="tabular-nums">
                        {Math.round(report.latest_review.confidence * 100)}%
                      </span>
                    ) : null}
                  </span>
                ) : null}
                <span className="text-xs text-muted-foreground">
                  {t("moderation.reporter")}{" "}
                  {report.reporter_id ? (
                    <Link
                      href={`/moderation/users/${report.reporter_id}`}
                      className="hover:text-primary hover:underline"
                    >
                      #{report.reporter_id}
                    </Link>
                  ) : (
                    t("moderation.anonymousReporter")
                  )}{" "}
                  · {formatDate(report.created_at)}
                </span>
              </div>

              <div className="flex flex-col gap-1 text-sm">
                <span className="text-xs text-muted-foreground">
                  {t("moderation.target")}:{" "}
                  {kind === "error" ? (
                    <ReportTargetLinks
                      storyId={report.story_id ?? null}
                      chapterId={report.chapter_id ?? null}
                    />
                  ) : report.target_type === "chapter" ? (
                    <Link
                      href={`/moderation/chapter/${report.target_id}`}
                      className="hover:text-primary hover:underline"
                    >
                      {t("moderation.targetKinds.chapter")} #{report.target_id}
                    </Link>
                  ) : report.target_type === "story" ? (
                    <Link
                      href={`/moderation/story/${report.target_id}`}
                      className="hover:text-primary hover:underline"
                    >
                      {t("moderation.targetKinds.story")} #{report.target_id}
                    </Link>
                  ) : (
                    `#${report.target_id}`
                  )}
                </span>
                {kind === "content" && report.policy_clause ? (
                  <p>
                    <span className="font-medium">{report.policy_clause}</span>
                    {report.reason ? ` — ${report.reason}` : null}
                  </p>
                ) : null}
                {kind === "error" && report.report_type ? (
                  <p>
                    <span className="font-medium">{report.report_type}</span>
                    {report.description ? ` — ${report.description}` : null}
                  </p>
                ) : null}
                {kind === "copyright" ? (
                  <div className="flex flex-col gap-1">
                    <p>
                      <span className="font-medium">
                        {report.full_name ?? t("moderation.anonymousReporter")}
                      </span>
                      {report.contact_email ? ` · ${report.contact_email}` : null}
                    </p>
                    {report.copyright_work ? (
                      <p className="text-muted-foreground">{report.copyright_work}</p>
                    ) : null}
                    {report.description ? <p>{report.description}</p> : null}
                  </div>
                ) : null}
                {report.resolution_note ? (
                  <p className="text-xs text-muted-foreground">{report.resolution_note}</p>
                ) : null}
              </div>

              <ReportActions
                kind={kind}
                reportId={report.id}
                status={report.status}
                note={report.resolution_note ?? null}
              />

              <div>
                <Link
                  href={`/moderation/reports/${kind}/${report.id}`}
                  className="text-xs font-medium text-primary underline underline-offset-4 hover:text-primary/80"
                >
                  {t("moderation.openCase")}
                </Link>
              </div>
            </li>
          ))}
        </ul>
      )}

      {reports.length > 0 ? (
        <Pager
          basePath={base}
          query={{
            status,
            ai_status: raw.ai_status,
            priority: raw.priority,
            assigned_to: raw.assigned_to,
            chapter_id: raw.chapter_id,
            sort: raw.sort,
          }}
          skip={skip}
          limit={REPORTS_PAGE_SIZE}
          hasNext={reports.length === REPORTS_PAGE_SIZE}
          total={page.total ?? undefined}
        />
      ) : null}
    </section>
  );
}

/** The two targets an error report can point at, each a link to its moderation case. */
function ReportTargetLinks({
  storyId,
  chapterId,
}: {
  storyId: number | null;
  chapterId: number | null;
}) {
  if (!storyId && !chapterId) return <span>{t("moderation.notSet")}</span>;
  return (
    <span className="inline-flex flex-wrap items-center gap-1.5">
      {storyId ? (
        <Link href={`/moderation/story/${storyId}`} className="hover:text-primary hover:underline">
          {t("moderation.targetKinds.story")} #{storyId}
        </Link>
      ) : null}
      {storyId && chapterId ? <span aria-hidden="true">/</span> : null}
      {chapterId ? (
        <Link
          href={`/moderation/chapter/${chapterId}`}
          className="hover:text-primary hover:underline"
        >
          {t("moderation.targetKinds.chapter")} #{chapterId}
        </Link>
      ) : null}
    </span>
  );
}
