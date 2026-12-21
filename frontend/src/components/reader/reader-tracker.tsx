"use client";

import { useEffect } from "react";

import { browserApi } from "@/lib/api/client";
import { saveProgress } from "@/lib/storage/reading-progress";

type Props = {
  storyId: number;
  storyTitle: string;
  chapterId: number;
  chapterOrder: number;
  chapterTitle: string;
  authenticated: boolean;
};

/**
 * Records reading progress: the last position locally (for "continue reading", gap G-04) and,
 * when signed in, upstream via `PATCH /reading-progress` — debounced 5 s and flushed when the
 * tab is hidden.
 */
export function ReaderTracker({
  storyId,
  storyTitle,
  chapterId,
  chapterOrder,
  chapterTitle,
  authenticated,
}: Props) {
  useEffect(() => {
    let timer: number | undefined;
    let lastSent = -1;

    function sync() {
      const position = Math.round(window.scrollY);
      saveProgress({
        storyId,
        storyTitle,
        chapterOrder,
        chapterTitle,
        position,
        updatedAt: new Date().toISOString(),
      });

      if (!authenticated) return;
      if (Math.abs(position - lastSent) < 40) return;
      lastSent = position;
      void browserApi.PATCH("/api/v1/reading-progress/{story_id}/{chapter_id}", {
        params: { path: { story_id: storyId, chapter_id: chapterId } },
        body: { position },
      });
    }

    function onScroll() {
      window.clearTimeout(timer);
      timer = window.setTimeout(sync, 5000);
    }

    function onHidden() {
      if (document.visibilityState === "hidden") {
        window.clearTimeout(timer);
        sync();
      }
    }

    saveProgress({
      storyId,
      storyTitle,
      chapterOrder,
      chapterTitle,
      position: 0,
      updatedAt: new Date().toISOString(),
    });

    window.addEventListener("scroll", onScroll, { passive: true });
    document.addEventListener("visibilitychange", onHidden);

    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("scroll", onScroll);
      document.removeEventListener("visibilitychange", onHidden);
    };
  }, [storyId, storyTitle, chapterId, chapterOrder, chapterTitle, authenticated]);

  return null;
}
