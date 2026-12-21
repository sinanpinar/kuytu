/**
 * Do these taxonomy slugs exist?
 *
 * A category or tag page resolves its slug through the cached taxonomy list, which means an unknown
 * slug can only be detected **after** the app starts rendering — and with partial prerendering the
 * shell has already been sent, so the answer is a `200` that merely looks like a 404. That is a soft
 * 404, and a crawler keeps spending budget on it.
 *
 * This module answers the question before rendering, so the proxy can emit a real `404` (the same
 * mechanism it already uses for a missing story id). Two properties make it cheap enough to run on
 * every taxonomy request:
 *
 * - **One list per 30 seconds.** The sets of active slugs are cached in-process, so a crawl of two
 *   hundred tag pages costs two API calls, not two hundred.
 * - **Fail open.** An unreachable or slow API returns `null`, and the request renders exactly as
 *   before. Hiding a real page because a cache was cold would be far worse than one soft 404.
 *
 * No `server-only` marker: like `lib/analytics/config.ts`, the proxy imports it outside the app
 * module graph.
 */

/** How long one answer is reused; a new category becomes visible within this window. */
export const TAXONOMY_CACHE_MS = 30_000;

/**
 * The proxy may not delay a document for a taxonomy check.
 */
const TAXONOMY_TIMEOUT_MS = 2_000;

/**
 * A slug missing from the cached list forces one fresh read. This cooldown bounds what a crawler
 * walking invented URLs can cost the API: at most one refresh every two seconds per kind.
 */
const REFRESH_COOLDOWN_MS = 2_000;

/** One page of the public list endpoints; the API caps `limit` at 100. */
const PAGE_SIZE = 100;

/** A guard against a pathological loop if the API ever ignores `skip`. */
const MAX_PAGES = 5;

type Kind = "categories" | "tags";

const cache = new Map<Kind, { at: number; slugs: Set<string> }>();

/** Last forced refresh per kind, so an invented slug cannot turn into an API request storm. */
const lastRefresh = new Map<Kind, number>();

/** Read every active slug of one kind, or `null` when the API cannot answer. */
async function loadSlugs(apiBaseUrl: string, kind: Kind): Promise<Set<string> | null> {
  const slugs = new Set<string>();
  try {
    for (let page = 0; page < MAX_PAGES; page += 1) {
      const response = await fetch(
        `${apiBaseUrl}/api/v1/${kind}?skip=${page * PAGE_SIZE}&limit=${PAGE_SIZE}`,
        {
          headers: { accept: "application/json" },
          cache: "no-store",
          signal: AbortSignal.timeout(TAXONOMY_TIMEOUT_MS),
        },
      );
      if (!response.ok) return null;
      const rows = (await response.json()) as { slug?: unknown; is_active?: unknown }[];
      if (!Array.isArray(rows)) return null;

      for (const row of rows) {
        if (typeof row.slug === "string" && row.is_active !== false) slugs.add(row.slug);
      }
      if (rows.length < PAGE_SIZE) return slugs;
    }
    // Capped: the list is longer than we are willing to walk, so no answer is better than a wrong
    // one — the caller fails open.
    return null;
  } catch {
    return null;
  }
}

/**
 * Does this slug exist right now?
 *
 * `true` / `false` are definitive answers; `null` means "could not tell" and the caller renders the
 * page as before.
 *
 * A slug missing from the cached set is **not** answered from the cache: the cache is up to 30
 * seconds old, and a category created a moment ago must not 404. So a miss buys one fresh read
 * (rate-limited by {@link REFRESH_COOLDOWN_MS}); only a slug that is still absent after that is
 * reported missing.
 */
export async function slugExists(
  apiBaseUrl: string | undefined,
  kind: Kind,
  slug: string,
): Promise<boolean | null> {
  if (!apiBaseUrl) return null;

  const now = Date.now();
  const hit = cache.get(kind);
  const fresh = hit && now - hit.at < TAXONOMY_CACHE_MS ? hit.slugs : null;
  if (fresh?.has(slug)) return true;

  const last = lastRefresh.get(kind) ?? 0;
  if (now - last < REFRESH_COOLDOWN_MS) {
    // A refresh just happened; the cached answer is the newest one available.
    if (fresh) return fresh.has(slug);
    return hit ? hit.slugs.has(slug) : null;
  }

  lastRefresh.set(kind, now);
  const refreshed = await loadSlugs(apiBaseUrl, kind);
  if (!refreshed) {
    // The API could not answer: keep the older set if there is one, otherwise stay silent.
    return hit ? hit.slugs.has(slug) : null;
  }

  cache.set(kind, { at: now, slugs: refreshed });
  return refreshed.has(slug);
}

/** `/category/<slug>` or `/tag/<slug>`, with or without a trailing slash. */
export const TAXONOMY_PATH = /^\/(category|tag)\/([^/]+)\/?$/;

/** Which list a path belongs to, or `null` when it is not a taxonomy path. */
export function taxonomyKind(pathname: string): { kind: Kind; slug: string } | null {
  const match = TAXONOMY_PATH.exec(pathname);
  if (!match) return null;
  const [, segment, rawSlug] = match;
  if (!segment || !rawSlug) return null;

  let slug = rawSlug;
  try {
    slug = decodeURIComponent(rawSlug);
  } catch {
    // A malformed escape cannot match a slug anyway; compare it raw and let the check fail.
  }
  return { kind: segment === "tag" ? "tags" : "categories", slug };
}
