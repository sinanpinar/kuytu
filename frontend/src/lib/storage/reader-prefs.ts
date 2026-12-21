/** Reader typography preferences, persisted per browser (memory-bank/reference/frontend.md §1). */

export const READER_PREFS_KEY = "kuytu:reader-prefs";

export type ReaderFont = "serif" | "sans";

export type ReaderPrefs = {
  fontSize: number;
  lineHeight: number;
  width: number;
  fontFamily: ReaderFont;
};

export const DEFAULT_READER_PREFS: ReaderPrefs = {
  fontSize: 17,
  lineHeight: 1.75,
  width: 68,
  fontFamily: "serif",
};

export const READER_LIMITS = {
  fontSize: { min: 16, max: 24, step: 1 },
  lineHeight: { min: 1.5, max: 2.1, step: 0.05 },
  width: { min: 52, max: 80, step: 2 },
} as const;

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, value));
}

/** Pure sanitiser: stored values may be stale, hand-edited or from an older version. */
export function parseReaderPrefs(raw: string | null): ReaderPrefs {
  if (!raw) return DEFAULT_READER_PREFS;

  try {
    const parsed = JSON.parse(raw) as Partial<ReaderPrefs>;
    return {
      fontSize: clamp(
        Number(parsed.fontSize),
        READER_LIMITS.fontSize.min,
        READER_LIMITS.fontSize.max,
      ),
      lineHeight: clamp(
        Number(parsed.lineHeight),
        READER_LIMITS.lineHeight.min,
        READER_LIMITS.lineHeight.max,
      ),
      width: clamp(Number(parsed.width), READER_LIMITS.width.min, READER_LIMITS.width.max),
      fontFamily: parsed.fontFamily === "sans" ? "sans" : "serif",
    };
  } catch {
    return DEFAULT_READER_PREFS;
  }
}

export function loadReaderPrefs(): ReaderPrefs {
  if (typeof window === "undefined") return DEFAULT_READER_PREFS;
  return parseReaderPrefs(window.localStorage.getItem(READER_PREFS_KEY));
}

export function saveReaderPrefs(prefs: ReaderPrefs): void {
  if (typeof window === "undefined") return;
  window.localStorage.setItem(READER_PREFS_KEY, JSON.stringify(prefs));
}
