import { EyeIcon, HeartIcon } from "lucide-react";
import Link from "next/link";

import { EmptyState } from "@/components/feedback/empty-state";
import { StatusBadge } from "@/components/ui/status-badge";
import type { StudioStoryListItem } from "@/lib/api/studio";
import { formatCompactNumber, formatDate, formatNumber, formatWordCount } from "@/lib/format";
import { t } from "@/lib/i18n";
import { CONTENT_STATUS } from "@/lib/status";

type Props = { stories: StudioStoryListItem[] };

/**
 * The author's own stories, drafts included (`GET /users/me/stories`). Server-rendered and
 * never cached: the list is personal and changes on every edit.
 *
 * Each row carries the status, the readership counters the card DTO already delivers (reads,
 * likes) and the length, so a draft and a live story are told apart at a glance.
 */
export function MyStories({ stories }: Props) {
  if (stories.length === 0) {
    return (
      <EmptyState
        title={t("studio.myStoriesEmptyTitle")}
        description={t("studio.myStoriesEmptyDescription")}
        action={{ label: t("studio.newStory"), href: "/studio/story/new" }}
      />
    );
  }

  return (
    <ul className="divide-y divide-border overflow-hidden rounded-lg border border-border">
      {stories.map((story) => (
        <li key={story.id}>
          <Link
            href={`/studio/story/${story.id}`}
            className="flex flex-col gap-1.5 px-(--density-inset) py-(--density-gap) transition-colors hover:bg-muted/50"
          >
            <span className="flex flex-wrap items-center justify-between gap-2">
              <span className="flex min-w-0 flex-wrap items-center gap-2">
                <span className="truncate text-sm font-medium">{story.title}</span>
                <StatusBadge value={story.status} map={CONTENT_STATUS} />
              </span>
              <span className="text-xs text-muted-foreground">{formatDate(story.created_at)}</span>
            </span>
            <span className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
              <span
                className="inline-flex items-center gap-1"
                title={`${formatNumber(story.view_count)} ${t("story.viewsLabel").toLowerCase()}`}
              >
                <EyeIcon aria-hidden="true" className="size-3.5" />
                <span className="sr-only">{t("story.viewsLabel")}: </span>
                <span className="tabular-nums">{formatCompactNumber(story.view_count)}</span>
              </span>
              <span
                className="inline-flex items-center gap-1"
                title={`${formatNumber(story.like_count)} ${t("story.likesLabel").toLowerCase()}`}
              >
                <HeartIcon aria-hidden="true" className="size-3.5" />
                <span className="sr-only">{t("story.likesLabel")}: </span>
                <span className="tabular-nums">{formatCompactNumber(story.like_count)}</span>
              </span>
              <span className="tabular-nums">{formatWordCount(story.word_count)}</span>
            </span>
          </Link>
        </li>
      ))}
    </ul>
  );
}
