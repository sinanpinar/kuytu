import Link from "next/link";
import { LockIcon } from "lucide-react";

import { ChapterActions } from "@/components/studio/chapter-actions";
import { STORY_STATUS_LABEL } from "@/components/studio/story-status";
import { EmptyState } from "@/components/feedback/empty-state";
import { Badge } from "@/components/ui/badge";
import type { StudioChapterList } from "@/lib/api/studio";
import { formatCoins, formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";

const CHAPTER_BADGE: Record<string, "default" | "secondary" | "outline" | "destructive"> = {
  draft: "outline",
  pending_review: "default",
  published: "secondary",
  rejected: "destructive",
  unpublished: "outline",
};

/** Chapters of a story with their state; every row opens the chapter editor. */
export function StudioChapterList({
  storyId,
  chapters,
}: {
  storyId: number;
  chapters: StudioChapterList[];
}) {
  if (chapters.length === 0) {
    return (
      <EmptyState
        title={t("studio.chaptersEmptyTitle")}
        description={t("studio.chaptersEmptyDescription")}
      />
    );
  }

  return (
    <ol className="divide-y divide-border overflow-hidden rounded-lg border border-border">
      {chapters.map((chapter) => (
        <li
          key={chapter.id}
          className="flex flex-col gap-2 px-(--density-inset) py-(--density-gap) transition-colors hover:bg-muted/40 sm:flex-row sm:items-center sm:justify-between"
        >
          <Link
            href={`/studio/story/${storyId}/chapter/${chapter.id}`}
            className="group flex min-w-0 flex-1 flex-col gap-1"
          >
            <span className="flex min-w-0 flex-wrap items-center gap-2">
              <span className="flex size-6 shrink-0 items-center justify-center rounded-md bg-muted font-mono text-xs text-muted-foreground">
                {chapter.ordering}
              </span>
              <span className="truncate text-sm font-medium group-hover:underline">
                {chapter.title}
              </span>
              <Badge variant={CHAPTER_BADGE[chapter.status] ?? "outline"}>
                {STORY_STATUS_LABEL[chapter.status] ?? chapter.status}
              </Badge>
              {chapter.ai_status && chapter.ai_status !== "unreviewed" ? (
                <Badge variant={chapter.ai_status === "needs_human" ? "destructive" : "outline"}>
                  {chapter.ai_status}
                </Badge>
              ) : null}
            </span>
            <span className="flex flex-wrap items-center gap-x-3 gap-y-1 pl-8 text-xs text-muted-foreground">
              <span>
                {formatNumber(chapter.word_count)} {t("studio.chapterWordCount")}
              </span>
              {chapter.is_free ? (
                <span className="text-success">{t("studio.isFreeLabel")}</span>
              ) : (
                <span className="flex items-center gap-1 text-coin">
                  <LockIcon aria-hidden="true" className="size-3" />
                  {formatCoins(chapter.price_coins)}
                </span>
              )}
              {chapter.reject_reason ? (
                <span className="text-destructive">{chapter.reject_reason}</span>
              ) : null}
            </span>
          </Link>
          <ChapterActions storyId={storyId} chapterId={chapter.id} status={chapter.status} />
        </li>
      ))}
    </ol>
  );
}
