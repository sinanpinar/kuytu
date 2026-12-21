"use client";

import { ListIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { t } from "@/lib/i18n";
import { readerPath } from "@/lib/paths";

type Chapter = {
  id: number;
  title: string;
  ordering: number;
  is_free: boolean;
  is_in_review?: boolean;
};

type Props = {
  storyId: number;
  storyTitle: string;
  chapters: Chapter[];
  currentOrder: number;
};

/** Table of contents for the reader; a sheet on phones, a side panel from `sm` up. */
export function ChapterToc({ storyId, storyTitle, chapters, currentOrder }: Props) {
  return (
    <Sheet>
      <SheetTrigger
        className="inline-flex h-8 items-center gap-1.5 rounded-full border border-border px-3 text-sm"
        aria-label={t("reader.tocTitle")}
      >
        <ListIcon aria-hidden="true" className="size-4" />
        <span className="hidden sm:inline">{t("reader.tocTitle")}</span>
      </SheetTrigger>
      <SheetContent side="left" className="w-full sm:max-w-sm">
        <SheetHeader>
          <SheetTitle className="line-clamp-2">{storyTitle}</SheetTitle>
        </SheetHeader>
        <nav aria-label={t("reader.tocTitle")} className="px-2 pb-6">
          <ol className="flex flex-col">
            {chapters.map((chapter) => {
              const current = chapter.ordering === currentOrder;
              if (chapter.is_in_review) {
                return (
                  <li
                    key={chapter.id}
                    className="flex items-center gap-3 px-3 py-2 text-sm opacity-60"
                  >
                    <span className="font-mono text-xs text-muted-foreground">
                      {chapter.ordering}
                    </span>
                    <span className="flex-1">{chapter.title}</span>
                    <span className="text-xs text-muted-foreground">
                      {t("moderation.chapterInReview")}
                    </span>
                  </li>
                );
              }
              return (
                <li key={chapter.id}>
                  <Button
                    render={<a href={readerPath(storyId, storyTitle, chapter.ordering)} />}
                    variant={current ? "secondary" : "ghost"}
                    size="sm"
                    className="h-auto w-full justify-start gap-3 py-2 text-left whitespace-normal"
                    aria-current={current ? "page" : undefined}
                  >
                    <span className="font-mono text-xs text-muted-foreground">
                      {chapter.ordering}
                    </span>
                    <span className="flex-1">{chapter.title}</span>
                    {!chapter.is_free ? (
                      <span className="text-xs text-muted-foreground">
                        {t("reader.lockedTitle")}
                      </span>
                    ) : null}
                  </Button>
                </li>
              );
            })}
          </ol>
        </nav>
      </SheetContent>
    </Sheet>
  );
}
