"use client";

import Link from "next/link";

import { EmptyState } from "@/components/feedback/empty-state";
import { Skeleton } from "@/components/ui/skeleton";
import { StatusBadge } from "@/components/ui/status-badge";
import { useMounted } from "@/hooks/use-mounted";
import { useStudioHistory } from "@/hooks/use-studio-history";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { CONTENT_STATUS } from "@/lib/status";

/**
 * Recent stories from this browser. The studio's own list comes from `GET /users/me/stories`;
 * this is a local convenience rail for the stories this author opened here, and it is never a
 * claim about all of them.
 */
export function StudioHistory() {
  const mounted = useMounted();
  const { entries } = useStudioHistory();

  if (!mounted) {
    return (
      <div className="flex flex-col gap-2">
        <Skeleton className="h-16 w-full" />
        <Skeleton className="h-16 w-full" />
      </div>
    );
  }

  if (entries.length === 0) {
    return (
      <EmptyState
        title={t("studio.historyEmptyTitle")}
        description={t("studio.historyEmptyDescription")}
      />
    );
  }

  return (
    <div className="flex flex-col gap-2">
      <ul className="divide-y divide-border overflow-hidden rounded-lg border border-border">
        {entries.map((entry) => (
          <li key={entry.storyId}>
            <Link
              href={`/studio/story/${entry.storyId}`}
              className="flex flex-wrap items-center justify-between gap-2 px-(--density-inset) py-(--density-gap) transition-colors hover:bg-muted/50"
            >
              <span className="flex min-w-0 items-center gap-2">
                <span className="truncate text-sm font-medium">{entry.title}</span>
                <StatusBadge value={entry.status} map={CONTENT_STATUS} />
              </span>
              <span className="text-xs text-muted-foreground">
                {entry.updatedAt ? formatDate(entry.updatedAt) : ""}
              </span>
            </Link>
          </li>
        ))}
      </ul>
      <p className="text-xs text-muted-foreground">{t("studio.historyNote")}</p>
    </div>
  );
}
