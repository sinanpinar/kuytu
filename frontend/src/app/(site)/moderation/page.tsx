import type { Metadata } from "next";
import Link from "next/link";

import { FilterChip } from "@/components/moderation/filter-chip";
import { QueueItem } from "@/components/moderation/queue-item";
import { Pager } from "@/components/pagination/pager";
import { EmptyState } from "@/components/feedback/empty-state";
import { SectionCard } from "@/components/ui/section-card";
import { getModerationQueuePage, type QueueFilters } from "@/lib/api/moderation";
import { getSessionClaims, readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";
import { buildQueryString, parseSkip } from "@/lib/search-params";

const PAGE_SIZE = 25;

type Search = {
  skip?: string;
  target_type?: string;
  ai_status?: string;
  priority?: string;
  assigned_to?: string;
  sort?: string;
};

type Props = { searchParams: Promise<Search> };

const TABS = [
  { key: "pending", label: t("moderation.tabPending"), aiStatus: undefined },
  { key: "needs_human", label: t("moderation.tabNeedsHuman"), aiStatus: "needs_human" },
  { key: "auto_decided", label: t("moderation.tabAutoDecided"), aiStatus: "auto_decided" },
  { key: "error", label: t("moderation.tabErrors"), aiStatus: "error" },
  { key: "all", label: t("moderation.tabAll"), aiStatus: "all" },
] as const;

const KINDS = [
  { key: "story", label: t("moderation.kindStories") },
  { key: "chapter", label: t("moderation.kindChapters") },
  { key: "report", label: t("moderation.kindReports") },
  { key: "all", label: t("moderation.kindAll") },
] as const;

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("moderation.queueTitle"), t("moderation.description"), "/moderation");
}

export default async function ModerationQueuePage({ searchParams }: Props) {
  const raw = await searchParams;
  const skip = parseSkip(raw, PAGE_SIZE);
  const kind = (raw.target_type ?? "story") as NonNullable<QueueFilters["targetType"]>;
  const tab = raw.ai_status ?? "pending";
  const filters: QueueFilters = {
    targetType: kind,
    aiStatus: raw.ai_status,
    priority: raw.priority,
    assignedTo: raw.assigned_to,
    sort: raw.sort ?? "oldest",
  };

  const token = await readAccessToken();
  const claims = await getSessionClaims();
  const page = token
    ? await getModerationQueuePage(token, filters, skip, PAGE_SIZE)
    : {
        counts: {
          needs_human: 0,
          auto_decided: 0,
          errors: 0,
          unreviewed: 0,
          human_resolved: 0,
          all: 0,
        },
        items: [],
        total: 0,
      };

  const counts = page.counts;
  const total = page.total ?? 0;
  const countFor = (key: string) =>
    key === "needs_human"
      ? counts.needs_human
      : key === "auto_decided"
        ? counts.auto_decided
        : key === "error"
          ? counts.errors
          : key === "pending"
            ? counts.unreviewed
            : counts.all;

  const base = {
    target_type: kind,
    priority: raw.priority,
    assigned_to: raw.assigned_to,
    sort: raw.sort,
  };

  const clearAllHref = `/moderation?target_type=${kind}`;
  const activeFilters = [
    raw.assigned_to === "me"
      ? {
          key: "me",
          label: t("moderation.assignedMe"),
          href: `/moderation${buildQueryString({ ...base, assigned_to: undefined })}`,
        }
      : null,
    raw.assigned_to === "unassigned"
      ? {
          key: "unassigned",
          label: t("moderation.assignedUnassigned"),
          href: `/moderation${buildQueryString({ ...base, assigned_to: undefined })}`,
        }
      : null,
    raw.priority === "high"
      ? {
          key: "high",
          label: t("moderation.priorityHigh"),
          href: `/moderation${buildQueryString({ ...base, priority: undefined })}`,
        }
      : null,
    raw.sort && raw.sort !== "oldest"
      ? {
          key: "sort",
          label:
            raw.sort === "priority" ? t("moderation.sortPriority") : t("moderation.sortNewest"),
          href: `/moderation${buildQueryString({ ...base, sort: undefined })}`,
        }
      : null,
    raw.ai_status && raw.ai_status !== "all"
      ? {
          key: "ai",
          label: TABS.find((entry) => entry.key === raw.ai_status)?.label ?? raw.ai_status,
          href: `/moderation${buildQueryString({ ...base, ai_status: undefined })}`,
        }
      : null,
  ].filter((item): item is { key: string; label: string; href: string } => item !== null);
  const filtersActive = activeFilters.length > 0;

  return (
    <section className="flex flex-col gap-(--density-section)">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h2 className="font-heading text-lg font-medium tracking-tight">
            {t("moderation.queueTitle")}
          </h2>
          <p className="text-sm text-muted-foreground">{t("moderation.queueDescription")}</p>
        </div>
        {filtersActive ? (
          <Link
            href={clearAllHref}
            className="text-xs text-primary underline underline-offset-4 hover:text-primary/80"
          >
            {t("moderation.clearFilters")}
          </Link>
        ) : null}
      </div>

      <SectionCard contentClassName="flex flex-col gap-(--density-gap)">
        <nav aria-label={t("moderation.queueTitle")} className="flex flex-wrap gap-1">
          {TABS.map((entry) => {
            const active = tab === entry.key;
            return (
              <Link
                key={entry.key}
                href={`/moderation${buildQueryString({ ...base, ai_status: entry.aiStatus })}`}
                aria-current={active ? "page" : undefined}
                className={`rounded-full border px-3 py-1 text-xs transition-colors ${
                  active
                    ? "border-primary bg-primary text-primary-foreground"
                    : "border-border text-muted-foreground hover:bg-muted hover:text-foreground"
                }`}
              >
                {entry.label} · {countFor(entry.key)}
              </Link>
            );
          })}
        </nav>

        <div className="flex flex-wrap items-center gap-1.5 text-xs">
          {KINDS.map((entry) => (
            <FilterChip
              key={entry.key}
              href={`/moderation${buildQueryString({
                ...base,
                target_type: entry.key,
                ai_status: raw.ai_status,
              })}`}
              active={kind === entry.key}
            >
              {entry.label}
            </FilterChip>
          ))}
          <span className="mx-2 h-4 w-px bg-border" />
          <FilterChip
            href={`/moderation${buildQueryString({
              ...base,
              ai_status: raw.ai_status,
              assigned_to: raw.assigned_to === "me" ? undefined : "me",
            })}`}
            active={raw.assigned_to === "me"}
          >
            {t("moderation.assignedMe")}
          </FilterChip>
          <FilterChip
            href={`/moderation${buildQueryString({
              ...base,
              ai_status: raw.ai_status,
              assigned_to: raw.assigned_to === "unassigned" ? undefined : "unassigned",
            })}`}
            active={raw.assigned_to === "unassigned"}
          >
            {t("moderation.assignedUnassigned")}
          </FilterChip>
          <FilterChip
            href={`/moderation${buildQueryString({
              ...base,
              ai_status: raw.ai_status,
              priority: raw.priority === "high" ? undefined : "high",
            })}`}
            active={raw.priority === "high"}
            destructive
          >
            {t("moderation.priorityHigh")}
          </FilterChip>
        </div>

        <nav
          aria-label={t("moderation.sortLabel")}
          className="flex flex-wrap items-center gap-1.5 text-xs"
        >
          <FilterChip
            href={`/moderation${buildQueryString({
              ...base,
              ai_status: raw.ai_status,
              sort: "newest",
            })}`}
            active={raw.sort === "newest"}
          >
            {t("moderation.sortNewest")}
          </FilterChip>
          <FilterChip
            href={`/moderation${buildQueryString({
              ...base,
              ai_status: raw.ai_status,
              sort: "oldest",
            })}`}
            active={!raw.sort || raw.sort === "oldest"}
          >
            {t("moderation.sortOldest")}
          </FilterChip>
          <FilterChip
            href={`/moderation${buildQueryString({
              ...base,
              ai_status: raw.ai_status,
              sort: "priority",
            })}`}
            active={raw.sort === "priority"}
          >
            {t("moderation.sortPriority")}
          </FilterChip>
        </nav>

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
              href={clearAllHref}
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
          {t("moderation.showing")} {total === 0 ? 0 : skip + 1}–
          {Math.min(skip + page.items.length, total)} {t("moderation.of")} {total}{" "}
          {t("moderation.casesLabel")}
        </span>
      </div>

      {page.items.length === 0 ? (
        filtersActive ? (
          <EmptyState
            title={t("moderation.noMatchTitle")}
            description={t("moderation.noMatchDescription")}
            action={{ label: t("moderation.clearFilters"), href: clearAllHref }}
          />
        ) : (
          <EmptyState
            title={t("moderation.queueEmpty")}
            description={t("moderation.queueEmptyDescription")}
          />
        )
      ) : (
        <ul className="flex flex-col gap-3">
          {page.items.map((item) => (
            <QueueItem
              key={`${item.target_type}-${item.id}`}
              item={item}
              currentUserId={claims.userId}
            />
          ))}
        </ul>
      )}

      <Pager
        basePath="/moderation"
        query={{ ...base, ai_status: raw.ai_status }}
        skip={skip}
        limit={PAGE_SIZE}
        hasNext={page.items.length === PAGE_SIZE}
        total={total}
      />
    </section>
  );
}
