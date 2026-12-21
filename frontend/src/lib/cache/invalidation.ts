/**
 * Which cached reads a mutation dirties, and nothing else.
 *
 * `catalog.ts` and `money.ts` mark their `"use cache"` functions with `cacheTag(...)`, but nothing
 * ever invalidated those tags, so an approval, a takedown or a plan edit stayed invisible for the
 * whole cache life (`stories` = minutes, `categories`/`tags`/`plans` = hours). This module maps a
 * mutating request path + method onto the tags it dirties, so the BFF tunnel can expire exactly
 * those after a successful call.
 *
 * It is a pure function on purpose: the mapping is the thing worth testing, and it must not reach
 * for the network or the request context.
 */

/** The tags `catalog.ts` / `money.ts` assign. Keep in step with those `cacheTag(...)` calls. */
export const CACHE_TAGS = {
  stories: "stories",
  categories: "categories",
  tags: "tags",
  plans: "plans",
  ads: "ads",
} as const;

const SAFE_METHODS = new Set(["GET", "HEAD", "OPTIONS"]);

/** `/api/v1/admin/subscription-plans` → `admin/subscription-plans` (no leading slash, no query). */
function normalize(path: string): string {
  const withoutQuery = path.split("?")[0] ?? path;
  return withoutQuery.replace(/^\/+/, "").replace(/^api\/v1\//, "");
}

function authorTag(userId: number): string {
  // The author shelf carries both `stories` and `author:{id}:stories`, so `stories` alone is
  // enough for the shelf; the profile itself is what this tag covers.
  return `author:${userId}`;
}

/**
 * Tags to expire for one request, or an empty list when the call cannot change a cached read.
 *
 * Deliberately narrow: a mutation not listed here changes only uncached data. Wallet, tips, orders
 * and notifications are read through `cache: "no-store"`, so they must not trigger a revalidation.
 * The network slot list is the one ads read that **is** cached (`getAdSlots` → `cacheTag("ads")`);
 * `getAd` is not, because it records an impression on every request.
 */
export function tagsToInvalidate(path: string, method: string, actorId: number | null): string[] {
  const verb = method.toUpperCase();
  if (SAFE_METHODS.has(verb)) return [];

  const route = normalize(path);
  const tags = new Set<string>();
  const add = (tag: string) => tags.add(tag);

  if (route === "subscription-plans" || route.startsWith("admin/subscription-plans")) {
    add(CACHE_TAGS.plans);
  }

  // The network slot list (`getAdSlots` → `cacheTag("ads")`): a placement edit changes the frame
  // URL and the boxes every page hands to its slots, and without this it stays invisible for the
  // whole cache life (ADR-143). Creating and updating a placement are the two routes; campaign
  // edits need no rule because `getAd` is uncached.
  if (route === "admin/ad-placements" || route.startsWith("admin/ad-placements/")) {
    add(CACHE_TAGS.ads);
  }

  // A bulk detach (ADR-040) rewrites the categories/tags of published stories, so both the
  // taxonomy pages *and* the catalogue go stale. It is checked before the two rules below because
  // `normalize()` keeps the `admin/` prefix, so `admin/categories/5/detach` matches neither of them.
  if (/^admin\/(categories|tags)\/\d+\/detach$/.test(route)) {
    add(CACHE_TAGS.categories);
    add(CACHE_TAGS.tags);
    add(CACHE_TAGS.stories);
    return [...tags];
  }

  if (route === "categories" || route.startsWith("categories/")) {
    add(CACHE_TAGS.categories);
  }

  if (route === "tags" || route.startsWith("tags/")) {
    add(CACHE_TAGS.tags);
  }

  // Any story, chapter, moderation decision on one, or AI-generation result changes the published
  // catalogue: a new story appears, a takedown removes one, an approval flips its status.
  const touchesCatalogue =
    route === "stories" ||
    route.startsWith("stories/") ||
    route.startsWith("moderation/queue/") ||
    route.startsWith("moderation/chapters/") ||
    route.startsWith("ai-stories/jobs/");
  if (touchesCatalogue) {
    add(CACHE_TAGS.stories);
  }

  // The caller's own profile. `DELETE /users/me` also unpublishes their stories (ADR-030).
  if (route === "users/me") {
    if (actorId !== null) add(authorTag(actorId));
    if (verb === "DELETE") add(CACHE_TAGS.stories);
  }

  return [...tags];
}
