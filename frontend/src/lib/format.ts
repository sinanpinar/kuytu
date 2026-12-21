/** Number, date and count formatting. Locale is fixed: the product is English-only. */
const LOCALE = "en-US";

const numberFormatter = new Intl.NumberFormat(LOCALE);
const dateFormatter = new Intl.DateTimeFormat(LOCALE, {
  day: "numeric",
  month: "short",
  year: "numeric",
});

export function formatNumber(value: number): string {
  return numberFormatter.format(value);
}

const compactFormatter = new Intl.NumberFormat(LOCALE, {
  notation: "compact",
  maximumFractionDigits: 1,
});

/**
 * A counter in a card meta line: `950`, `1.2K`, `15K`.
 *
 * Used for read, like and favourite counts, where the exact number is available on hover and the
 * card has one line to spare (the full number would crowd the 3-column grid).
 */
export function formatCompactNumber(value: number): string {
  return compactFormatter.format(value);
}

export function formatDate(value: string | Date): string {
  const date = value instanceof Date ? value : new Date(value);
  return Number.isNaN(date.getTime()) ? "—" : dateFormatter.format(date);
}

/**
 * The API sends MySQL `DATETIME` values without a zone (`"2026-11-03T08:20:50"`) even though they
 * are UTC. `new Date(value)` would read that as local time — three hours off in Istanbul and a
 * wrong "Today" bucket after midnight — so the missing marker is added explicitly.
 */
export function parseApiDate(value: string | Date): Date {
  if (value instanceof Date) return value;
  const hasZone = /(?:Z|[+-]\d{2}:?\d{2})$/i.test(value.trim());
  return new Date(hasZone ? value.trim() : `${value.trim()}Z`);
}

/** Words, not characters: the backend stores `word_count` per story and chapter. */
export function formatWordCount(words: number): string {
  return `${formatNumber(words)} ${words === 1 ? "word" : "words"}`;
}

/** Rough reading time at 220 words per minute, at least one minute. */
export function readingMinutes(words: number): number {
  return Math.max(1, Math.round(words / 220));
}

export function formatCoins(coins: number): string {
  return `${formatNumber(coins)} ${coins === 1 ? "coin" : "coins"}`;
}

const timeFormatter = new Intl.DateTimeFormat(LOCALE, { hour: "2-digit", minute: "2-digit" });

const calendarFormatter = new Intl.DateTimeFormat(LOCALE, {
  day: "numeric",
  month: "long",
  year: "numeric",
  timeZone: "UTC",
});

/**
 * A `YYYY-MM-DD` calendar date, rendered without a timezone shift.
 *
 * `new Date("2026-11-16")` is UTC midnight, so formatting it in a negative offset would print the
 * previous day. A legal effective date must not move depending on where the page is rendered.
 */
export function formatCalendarDate(value: string): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value.trim());
  if (!match) return value;
  const date = new Date(Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3])));
  return Number.isNaN(date.getTime()) ? value : calendarFormatter.format(date);
}

/** Absolute timestamp for `<time dateTime>` and the `title` tooltip. */
export function formatDateTime(value: string | Date): string {
  const date = parseApiDate(value);
  if (Number.isNaN(date.getTime())) return "—";
  return `${dateFormatter.format(date)}, ${timeFormatter.format(date)}`;
}

/**
 * "just now" / "5 min ago" / "3 h ago" / "2 days ago". Callers must render this only after
 * hydration (`useMounted`): it depends on the wall clock, so server and client would disagree.
 */
/** Masks `reader@example.com` as `r•••@example.com` so a screenshot leaks no address. */
export function maskEmail(email: string): string {
  const [local = "", domain] = email.split("@");
  if (!domain) return email;
  const head = local.slice(0, 1);
  return `${head}${"•".repeat(Math.max(1, Math.min(4, local.length - 1)))}@${domain}`;
}

export function formatRelativeTime(value: string | Date, now: Date = new Date()): string {
  const date = parseApiDate(value);
  if (Number.isNaN(date.getTime())) return "—";

  const seconds = Math.round((now.getTime() - date.getTime()) / 1000);
  if (seconds < 60) return "just now";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  const days = Math.floor(hours / 24);
  if (days < 30) return `${days} ${days === 1 ? "day" : "days"} ago`;
  return formatDate(date);
}
