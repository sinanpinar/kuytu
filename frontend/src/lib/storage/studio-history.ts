/**
 * Studio history: the ids of stories this browser opened in the studio.
 *
 * `GET /users/me/stories` is the authority for an author's own stories; this list exists so the
 * studio landing page can offer a one-click way back to the last few that were opened here.
 */

export const STUDIO_HISTORY_KEY = "kuytu:studio-history";
export const STUDIO_HISTORY_LIMIT = 8;

export type StudioEntry = {
  storyId: number;
  title: string;
  status: string;
  updatedAt: string;
};

export function parseStudioHistory(raw: string | null): StudioEntry[] {
  if (!raw) return [];

  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];

    return parsed
      .filter(
        (entry): entry is StudioEntry =>
          Boolean(entry) &&
          typeof entry === "object" &&
          typeof (entry as StudioEntry).storyId === "number" &&
          typeof (entry as StudioEntry).title === "string" &&
          typeof (entry as StudioEntry).status === "string",
      )
      .map((entry) => ({
        storyId: entry.storyId,
        title: entry.title,
        status: entry.status,
        updatedAt: typeof entry.updatedAt === "string" ? entry.updatedAt : "",
      }))
      .slice(0, STUDIO_HISTORY_LIMIT);
  } catch {
    return [];
  }
}

/** Newest first, one row per story, capped — pure so it can be unit tested. */
export function upsertStudioEntry(list: StudioEntry[], entry: StudioEntry): StudioEntry[] {
  return [entry, ...list.filter((item) => item.storyId !== entry.storyId)].slice(
    0,
    STUDIO_HISTORY_LIMIT,
  );
}

export function loadStudioHistory(): StudioEntry[] {
  if (typeof window === "undefined") return [];
  return parseStudioHistory(window.localStorage.getItem(STUDIO_HISTORY_KEY));
}

export function saveStudioHistory(list: StudioEntry[]): void {
  if (typeof window === "undefined") return;
  window.localStorage.setItem(STUDIO_HISTORY_KEY, JSON.stringify(list));
}

export function rememberStudioEntry(entry: StudioEntry): void {
  saveStudioHistory(upsertStudioEntry(loadStudioHistory(), entry));
}
