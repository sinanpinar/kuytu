import { CheckIcon, LockIcon } from "lucide-react";

import type { ChapterListItem } from "@/lib/api/catalog";
import { formatCoins, formatWordCount } from "@/lib/format";
import { t } from "@/lib/i18n";
import { readerPath } from "@/lib/paths";

type Props = {
  storyId: number;
  storyTitle: string;
  chapters: ChapterListItem[];
};

/**
 * Chapter list with the price of every locked chapter; every row opens the reader.
 *
 * The row is one link: number, title, length and the free/locked badge. Hovering tints the row and
 * turns the title primary, so the whole line reads as the click target it is.
 */
export function ChapterList({ storyId, storyTitle, chapters }: Props) {
  if (chapters.length === 0) {
    return <p className="text-sm text-muted-foreground">{t("story.noChapters")}</p>;
  }

  return (
    <ol className="divide-y divide-border overflow-hidden rounded-xl border border-border bg-card">
      {chapters.map((chapter) => (
        <li key={chapter.id}>
          {chapter.is_in_review ? (
            <div className="flex items-center gap-3 px-(--density-inset) py-(--density-gap) opacity-60">
              <span className="grid size-7 shrink-0 place-items-center rounded-full bg-muted font-mono text-xs text-muted-foreground">
                {chapter.ordering}
              </span>
              <span className="min-w-0 flex-1 truncate text-sm">{chapter.title}</span>
              <span className="shrink-0 text-xs text-muted-foreground">
                {t("moderation.chapterInReview")}
              </span>
            </div>
          ) : (
            <a
              href={readerPath(storyId, storyTitle, chapter.ordering)}
              className="group flex items-center gap-3 px-(--density-inset) py-(--density-gap) transition-colors hover:bg-muted/60 focus-visible:bg-muted/60 focus-visible:outline-none"
            >
              <span className="grid size-7 shrink-0 place-items-center rounded-full bg-muted font-mono text-xs text-muted-foreground transition-colors group-hover:bg-background">
                {chapter.ordering}
              </span>
              <span className="min-w-0 flex-1 truncate text-sm transition-colors group-hover:text-primary">
                {chapter.title}
              </span>
              <span className="flex shrink-0 items-center gap-2 text-xs">
                <span className="hidden text-muted-foreground sm:inline">
                  {formatWordCount(chapter.word_count)}
                </span>
                {chapter.is_free ? (
                  <span className="inline-flex items-center gap-1 text-success">
                    <CheckIcon aria-hidden="true" className="size-3" />
                    {t("story.chapterFree")}
                  </span>
                ) : (
                  <span className="inline-flex items-center gap-1 text-coin">
                    <LockIcon aria-hidden="true" className="size-3" />
                    {formatCoins(chapter.price_coins)}
                  </span>
                )}
              </span>
            </a>
          )}
        </li>
      ))}
    </ol>
  );
}
