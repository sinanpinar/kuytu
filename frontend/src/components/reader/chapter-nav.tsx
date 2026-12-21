import { ChevronLeftIcon, ChevronRightIcon } from "lucide-react";
import Link from "next/link";

import { buttonVariants } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { readerPath } from "@/lib/paths";
import { cn } from "@/lib/utils";

type Neighbour = { order: number; title: string };

type Props = {
  storyId: number;
  storyTitle: string;
  previous: Neighbour | null;
  next: Neighbour | null;
};

/**
 * Previous/next links, disabled at the ends of the story.
 *
 * "Next" is the primary action — finishing a chapter should offer the continuation, not a
 * generic outline button — and both keep the chapter title as the second line so a reader knows
 * what they are moving to before clicking.
 */
export function ChapterNav({ storyId, storyTitle, previous, next }: Props) {
  // A single neighbour spans both columns: at the start or the end of a story the one available
  // action deserves the full width, and on a phone half a column clips its title.
  const singleColumn = Boolean(previous) !== Boolean(next);

  return (
    <nav
      aria-label={t("reader.tocTitle")}
      className="grid grid-cols-2 items-stretch gap-3 border-t border-border pt-4"
    >
      {previous ? (
        <Link
          href={readerPath(storyId, storyTitle, previous.order)}
          rel="prev"
          className={cn(
            buttonVariants({ variant: "outline" }),
            "h-auto min-w-0 flex-col items-start gap-0.5 py-2.5 text-left whitespace-normal",
            !next && "col-span-2",
          )}
        >
          <span className="flex items-center gap-1 text-xs text-muted-foreground">
            <ChevronLeftIcon aria-hidden="true" className="size-3" />
            {t("reader.previous")}
          </span>
          <span className="line-clamp-1 w-full text-sm font-medium">{previous.title}</span>
        </Link>
      ) : singleColumn ? null : (
        <span />
      )}

      {next ? (
        <Link
          href={readerPath(storyId, storyTitle, next.order)}
          rel="next"
          className={cn(
            buttonVariants(),
            "h-auto min-w-0 flex-col items-end gap-0.5 py-2.5 text-right whitespace-normal",
            !previous && "col-span-2",
          )}
        >
          <span className="flex items-center gap-1 text-xs opacity-80">
            {t("reader.nextChapter")}
            <ChevronRightIcon aria-hidden="true" className="size-3" />
          </span>
          <span className="line-clamp-1 w-full text-sm font-medium">{next.title}</span>
        </Link>
      ) : singleColumn ? null : (
        <span />
      )}
    </nav>
  );
}
