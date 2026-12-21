/**
 * Does this story or chapter exist?
 *
 * A story page and the reader resolve their id while rendering, which means an id that does not
 * exist can only be detected **after** the app starts streaming — and with partial prerendering the
 * shell has already been sent, so the answer is a `200` that merely looks like a 404. That is a soft
 * 404, and a crawler keeps spending budget on it. `generateMetadata` cannot fix it either: the
 * metadata phase runs concurrently with the shell, so its `notFound()` cannot change a status that
 * has already been written (measured: `/story/99999999/does-not-exist` answered 200 even though
 * `generateMetadata` called `notFound()` — F-20).
 *
 * This module answers the question **before** rendering, so the proxy can emit a real `404` — the
 * same mechanism it already uses for a missing taxonomy slug (`lib/taxonomy/slugs.ts`) and for the
 * slug-less `/story/{id}`. Three properties make it cheap enough to run on every content request:
 *
 * - **A cache per id.** A positive answer is reused for its whole lifetime, so a walk through one
 *   story's chapters costs one story read and one chapter-list read, not one per page.
 * - **A missing answer is re-verified.** Story ids are dense, so a crawler guessing ids fills the
 *   cache with negatives; but a story published a moment ago must never 404 because we asked about
 *   it a moment too early. A negative answer therefore buys one fresh read, rate-limited by
 *   {@link REFRESH_COOLDOWN_MS} — the same trade the taxonomy module makes.
 * - **Fail open.** An unreachable or slow API returns `null`, and the request renders exactly as
 *   before. Hiding a real page because a cache was cold would be far worse than one soft 404.
 *
 * No `server-only` marker: like `lib/taxonomy/slugs.ts` and `lib/analytics/config.ts`, the proxy
 * imports it outside the app module graph.
 */

/** How long a story's existence is reused. */
export const STORY_CACHE_MS = 30_000;

/**
 * How long a chapter list is reused. Longer than a story, because a published story's chapters are
 * appended at the end: a cached miss for `/3` only becomes wrong when chapter 3 is published, which
 * also changes the story page.
 */
export const CHAPTER_CACHE_MS = 60_000;

/** The proxy may not delay a document for an existence check. */
const CONTENT_TIMEOUT_MS = 2_000;

/** A missing id buys one fresh read. This bounds what a crawler guessing ids can cost the API. */
const REFRESH_COOLDOWN_MS = 2_000;

/** The chapter list's page size here; the API caps `limit` at 100. */
const CHAPTER_PAGE_SIZE = 100;

/**
 * How many chapter-list pages the proxy will walk for one existence check (ADR-119).
 *
 * 10 000 chapters is far past any real story and bounds what a crawler can cost the API: past it the
 * answer is `null`, so the page renders as before instead of taking a wrong 404.
 */
const MAX_CHAPTER_PAGES = 100;

/** Bounds on the caches: the proxy process is long-lived, so they cannot grow without limit. */
const STORY_CACHE_LIMIT = 500;
const CHAPTER_CACHE_LIMIT = 200;

type StoryEntry = { at: number; exists: boolean };

/**
 * `orderings: null` means the answer is not provable — the list was longer than one page, so an
 * absent order means "unknown", not "missing". The caller fails open on `null`.
 */
type ChapterEntry = { at: number; orderings: Set<number> | null };

const stories = new Map<number, StoryEntry>();
const chapters = new Map<number, ChapterEntry>();

/** Last forced refresh per id, so an invented id cannot turn into an API request storm. */
const lastStoryRefresh = new Map<number, number>();
const lastChapterRefresh = new Map<number, number>();

/** Insert while keeping the map bounded; re-inserting on a hit keeps the oldest entry last. */
function remember<T>(cache: Map<number, T>, key: number, value: T, limit: number): void {
  cache.delete(key);
  cache.set(key, value);
  while (cache.size > limit) {
    const oldest = cache.keys().next();
    if (oldest.done) break;
    cache.delete(oldest.value);
  }
}

/**
 * Read one story, anonymously, and report whether it exists.
 *
 * `404` is definitive (the API hides an unpublished story from an anonymous reader), `200` is
 * definitive, and everything else — a 5xx, a timeout, a network failure — is `null`.
 */
async function loadStory(apiBaseUrl: string, storyId: number): Promise<boolean | null> {
  try {
    const response = await fetch(`${apiBaseUrl}/api/v1/stories/${storyId}`, {
      headers: { accept: "application/json" },
      cache: "no-store",
      signal: AbortSignal.timeout(CONTENT_TIMEOUT_MS),
    });
    if (response.status === 404) return false;
    if (!response.ok) return null;
    return true;
  } catch {
    return null;
  }
}

/**
 * Read one page of a story's chapter list: the orders it carries, and how many exist in total.
 *
 * `404` means the story does not exist **or is not published** (the endpoint's own contract), which
 * is also a definitive "no chapter here". The `X-Total-Count` header says how many chapters the
 * reader can see (ADR-119), so the caller can walk every page instead of guessing from a full one.
 */
async function loadChapterPage(
  apiBaseUrl: string,
  storyId: number,
  skip: number,
): Promise<{ orderings: number[]; total: number | null } | false | null> {
  try {
    const response = await fetch(
      `${apiBaseUrl}/api/v1/stories/${storyId}/chapters?limit=${CHAPTER_PAGE_SIZE}&skip=${skip}`,
      {
        headers: { accept: "application/json" },
        cache: "no-store",
        signal: AbortSignal.timeout(CONTENT_TIMEOUT_MS),
      },
    );
    if (response.status === 404) return false;
    if (!response.ok) return null;

    const rows = (await response.json()) as { ordering?: unknown }[];
    if (!Array.isArray(rows)) return null;

    const header = response.headers.get("x-total-count");
    const parsed = header === null ? Number.NaN : Number.parseInt(header, 10);
    const orderings = rows
      .map((row) => (typeof row.ordering === "number" ? row.ordering : null))
      .filter((ordering): ordering is number => ordering !== null);
    return { orderings, total: Number.isFinite(parsed) ? parsed : null };
  } catch {
    return null;
  }
}

/**
 * Read one story's chapter list and report the orders it carries.
 *
 * `false` is "no chapter here": the story is gone or unpublished. `null` is "could not tell" and
 * covers three cases — a non-404 failure, an API that sent no count (walking it blind could loop
 * forever), and a walk that hit {@link MAX_CHAPTER_PAGES}.
 *
 * The walk is what makes a long story honest (ADR-119). Before the count existed this function
 * treated a full page as "unknown", so a story with more than one page of chapters answered a soft
 * `200` for every reading order past the first page.
 */
async function loadChapterOrders(
  apiBaseUrl: string,
  storyId: number,
): Promise<Set<number> | null | false> {
  const first = await loadChapterPage(apiBaseUrl, storyId, 0);
  if (first === null) return null;
  if (first === false) return false;

  const orderings = new Set<number>(first.orderings);
  if (first.total === null) {
    // No count: keep the pre-ADR-119 behaviour for an API that does not send one. A full page is
    // not a "no", so the answer stays unknown rather than becoming a wrong 404.
    return first.orderings.length >= CHAPTER_PAGE_SIZE ? null : orderings;
  }

  // A short page is the whole list, whatever the header says — trust the rows we can see.
  if (first.orderings.length < CHAPTER_PAGE_SIZE) return orderings;

  for (let page = 1; page < MAX_CHAPTER_PAGES; page += 1) {
    const next = await loadChapterPage(apiBaseUrl, storyId, page * CHAPTER_PAGE_SIZE);
    if (next === null || next === false) return null;
    for (const ordering of next.orderings) orderings.add(ordering);
    if (next.orderings.length < CHAPTER_PAGE_SIZE) return orderings;
    if (orderings.size >= first.total) return orderings;
  }

  // The story is longer than this proxy is willing to walk. Saying "missing" would be a guess.
  return null;
}

/**
 * Does this story exist right now?
 *
 * `true` / `false` are definitive answers; `null` means "could not tell" and the caller renders the
 * page as before.
 */
export async function storyExists(
  apiBaseUrl: string | undefined,
  storyId: number,
): Promise<boolean | null> {
  if (!apiBaseUrl) return null;

  const now = Date.now();
  const hit = stories.get(storyId);
  if (hit && now - hit.at < STORY_CACHE_MS) {
    // A "yes" is trusted for its lifetime; a "no" is re-verified, because the story may have been
    // published since (dense ids make a guessed id a plausible probe).
    if (hit.exists) {
      remember(stories, storyId, hit, STORY_CACHE_LIMIT);
      return true;
    }
    if (now - (lastStoryRefresh.get(storyId) ?? 0) < REFRESH_COOLDOWN_MS) return false;
  }

  lastStoryRefresh.set(storyId, now);
  const fresh = await loadStory(apiBaseUrl, storyId);
  if (fresh === null) {
    // The API could not answer: keep the older answer if there is one, otherwise stay silent.
    return hit ? hit.exists : null;
  }

  remember(stories, storyId, { at: now, exists: fresh }, STORY_CACHE_LIMIT);
  return fresh;
}

/**
 * Does this story carry a chapter at this reading order?
 *
 * Locked chapters count as present: their body is the product, but the page must still render the
 * paywall with a `200`. Only a definitive absence becomes `false`.
 */
export async function chapterExists(
  apiBaseUrl: string | undefined,
  storyId: number,
  ordering: number,
): Promise<boolean | null> {
  if (!apiBaseUrl) return null;

  const now = Date.now();
  const hit = chapters.get(storyId);
  const cached = hit && now - hit.at < CHAPTER_CACHE_MS ? hit : null;

  if (cached?.orderings?.has(ordering)) {
    remember(chapters, storyId, cached, CHAPTER_CACHE_LIMIT);
    return true;
  }
  // An unprovable answer cannot say "missing", and a provable "no" is re-verified because the
  // chapter may have been published since the list was read.
  if (cached?.orderings === null) return null;
  if (cached && now - (lastChapterRefresh.get(storyId) ?? 0) < REFRESH_COOLDOWN_MS) return false;

  lastChapterRefresh.set(storyId, now);
  const loaded = await loadChapterOrders(apiBaseUrl, storyId);
  if (loaded === null) return cached ? (cached.orderings?.has(ordering) ?? null) : null;
  if (loaded === false) {
    // The story is gone or unpublished, so no chapter of it can exist.
    remember(chapters, storyId, { at: now, orderings: new Set<number>() }, CHAPTER_CACHE_LIMIT);
    return false;
  }

  remember(chapters, storyId, { at: now, orderings: loaded }, CHAPTER_CACHE_LIMIT);
  return loaded.has(ordering);
}

/**
 * `/story/{id}/{slug}` and `/story/{id}/{slug}/{order}`, with or without a trailing slash.
 *
 * The slug-less `/story/{id}` is deliberately **not** matched: `canonicalStoryRedirect` owns that
 * form and already answers a real 404 for an unknown id.
 */
export const STORY_DOCUMENT_PATH = /^\/story\/([^/]+)\/([^/]+)(?:\/([^/]+))?\/?$/;

/**
 * The id (and the reading order, when the path names a chapter) this path claims.
 *
 * A segment that is not a positive integer becomes `0`, which no id or order ever has: the pages
 * cannot render such a path either, so the caller answers 404 instead of streaming a 200.
 */
export function storyDocumentTarget(
  pathname: string,
): { storyId: number; ordering: number | null } | null {
  const match = STORY_DOCUMENT_PATH.exec(pathname);
  if (!match) return null;
  const [, rawId, , rawOrder] = match;

  const storyId = positiveInt(rawId);
  if (storyId === null) return { storyId: 0, ordering: null };

  const ordering = rawOrder === undefined ? null : (positiveInt(rawOrder) ?? 0);
  return { storyId, ordering };
}

/** A positive integer, or `null` — the same rule the pages apply to their segments. */
function positiveInt(raw: string | undefined): number | null {
  if (raw === undefined) return null;
  const value = Number.parseInt(raw, 10);
  return Number.isFinite(value) && value > 0 ? value : null;
}
