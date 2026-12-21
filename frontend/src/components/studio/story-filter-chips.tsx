import Link from "next/link";

import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { buildQueryString } from "@/lib/search-params";
import { CONTENT_STATUS } from "@/lib/status";
import { cn } from "@/lib/utils";

/** The statuses a story can be filtered by, in workflow order. */
export const STORY_STATUS_FILTERS = [
  "draft",
  "pending_review",
  "published",
  "rejected",
  "unpublished",
] as const;

export type StoryStatusFilter = (typeof STORY_STATUS_FILTERS)[number];

export type StoryStatusCounts = Record<StoryStatusFilter | "all", number>;

/** `?status=` as the filter understands it; anything else (including `undefined`) is "all". */
export function parseStoryStatusFilter(raw: string | undefined): StoryStatusFilter | null {
  return STORY_STATUS_FILTERS.find((value) => value === raw) ?? null;
}

/**
 * The studio's status filter: plain links, so a filtered shelf is shareable and the back button
 * steps through the statuses. The counts come from the author's own list (`GET /users/me/stories`),
 * which the page reads in full anyway — no extra request, and the number on a chip is the number
 * the chip shows.
 */
export function StoryFilterChips({
  value,
  counts,
}: {
  value: StoryStatusFilter | null;
  counts: StoryStatusCounts;
}) {
  const entries: { value: StoryStatusFilter | null; label: string; count: number }[] = [
    { value: null, label: t("studio.filters.all"), count: counts.all },
    ...STORY_STATUS_FILTERS.map((status) => {
      const entry = CONTENT_STATUS[status];
      return { value: status, label: entry ? t(entry.label) : status, count: counts[status] };
    }),
  ];

  return (
    <nav aria-label={t("studio.filters.label")} className="flex flex-col gap-1.5">
      <span className="text-xs font-medium text-muted-foreground">{t("studio.filters.label")}</span>
      <ul className="flex flex-wrap items-center gap-1.5">
        {entries.map((entry) => {
          const active = value === entry.value;
          const href = entry.value
            ? `/studio${buildQueryString({ status: entry.value })}`
            : "/studio";
          return (
            <li key={entry.value ?? "all"}>
              <Link
                href={href}
                aria-current={active ? "page" : undefined}
                scroll={false}
                className={cn(
                  "inline-flex h-8 items-center gap-1 rounded-full border px-3 text-xs font-medium transition-colors",
                  active
                    ? "border-primary bg-primary text-primary-foreground"
                    : "border-border bg-background text-muted-foreground hover:bg-muted hover:text-foreground",
                )}
              >
                {entry.label}
                <span className="text-[10px] tabular-nums opacity-75">
                  {formatNumber(entry.count)}
                </span>
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
