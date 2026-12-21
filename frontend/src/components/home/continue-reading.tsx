"use client";

import { BookOpenIcon } from "lucide-react";

import { useMounted } from "@/hooks/use-mounted";
import { t } from "@/lib/i18n";
import { readerPath } from "@/lib/paths";
import { loadProgress } from "@/lib/storage/reading-progress";

/**
 * "Continue reading" from this browser. The backend records progress but cannot return it
 * (gap G-04), so the entry comes from `localStorage` and only appears after hydration.
 */
export function ContinueReading() {
  const mounted = useMounted();
  const entry = mounted ? loadProgress() : null;

  if (!entry) return null;

  return (
    <section className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)">
      <h2 className="font-heading text-sm font-medium tracking-tight">{t("home.continueTitle")}</h2>
      <a
        href={readerPath(entry.storyId, entry.storyTitle, entry.chapterOrder)}
        className="flex items-start gap-2 text-sm hover:text-primary"
      >
        <BookOpenIcon aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
        <span className="flex min-w-0 flex-col">
          <span className="truncate font-medium">{entry.storyTitle}</span>
          <span className="truncate text-xs text-muted-foreground">
            {entry.chapterTitle} · {t("home.continueDescription")}
          </span>
        </span>
      </a>
    </section>
  );
}
