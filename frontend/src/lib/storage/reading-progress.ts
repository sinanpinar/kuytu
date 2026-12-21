/**
 * Last reading position, stored per browser. The backend can write progress but not read it
 * (gap G-04), so "continue reading" uses this entry only.
 */

export const READING_PROGRESS_KEY = "kuytu:reading-progress";

export type LocalProgress = {
  storyId: number;
  storyTitle: string;
  chapterOrder: number;
  chapterTitle: string;
  position: number;
  updatedAt: string;
};

export function parseProgress(raw: string | null): LocalProgress | null {
  if (!raw) return null;

  try {
    const parsed = JSON.parse(raw) as Partial<LocalProgress>;
    if (
      typeof parsed.storyId !== "number" ||
      typeof parsed.chapterOrder !== "number" ||
      typeof parsed.storyTitle !== "string" ||
      typeof parsed.chapterTitle !== "string"
    ) {
      return null;
    }

    return {
      storyId: parsed.storyId,
      storyTitle: parsed.storyTitle,
      chapterOrder: parsed.chapterOrder,
      chapterTitle: parsed.chapterTitle,
      position: typeof parsed.position === "number" ? parsed.position : 0,
      updatedAt: typeof parsed.updatedAt === "string" ? parsed.updatedAt : new Date().toISOString(),
    };
  } catch {
    return null;
  }
}

export function loadProgress(): LocalProgress | null {
  if (typeof window === "undefined") return null;
  return parseProgress(window.localStorage.getItem(READING_PROGRESS_KEY));
}

export function saveProgress(entry: LocalProgress): void {
  if (typeof window === "undefined") return;
  window.localStorage.setItem(READING_PROGRESS_KEY, JSON.stringify(entry));
}
