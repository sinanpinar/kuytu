import { cacheLife, cacheTag } from "next/cache";

import { cachedServerApi, serverApi } from "@/lib/api/server";
import type { components } from "@/lib/api/types";

export type StoryListItem = components["schemas"]["StoryListDto"];
export type StoryDetail = components["schemas"]["StoryDto"];
export type ChapterListItem = components["schemas"]["ChapterListDto"];
export type Category = components["schemas"]["CategoryDto"];
export type Tag = components["schemas"]["TagDto"];
export type AuthorProfile = components["schemas"]["UserPublicDto"];
export type AdCreative = components["schemas"]["AdDto"];
export type AdSlotConfig = components["schemas"]["AdSlotDto"];

export type StoriesQuery = {
  skip?: number;
  limit?: number;
  /**
   * Search box value. Every word has to appear in the title, the description, a category name or
   * a tag name — `magic dragons` only matches stories that carry both words.
   */
  q?: string;
  /** Taxonomy landing pages only (`/category/<slug>`); the discovery page sends `q`. */
  category?: number[];
  /** Tag landing page only (`/tag/<slug>`). */
  tag?: string;
  sort?: "newest" | "oldest" | "popular" | "most_read" | "most_liked";
};

export type StoriesPage = {
  stories: StoryListItem[];
  /** Total matches before `skip`/`limit`, from the `X-Total-Count` header (`null` if absent). */
  total: number | null;
};

/**
 * The API caps every list at 100 rows (`app/api/v1/pagination.py`). The taxonomy grows with the
 * catalogue, so the catalog helpers page through it instead of silently dropping rows beyond the
 * first page.
 */
const TAXONOMY_PAGE_SIZE = 100;

/** The chapter list's page size; the API caps `limit` at 100 (ADR-119). */
const CHAPTER_PAGE_SIZE = 100;

/**
 * How many chapter pages one story page will fetch. Past it the table of contents is truncated —
 * 10 000 chapters is beyond any real story, and the bound keeps one page view from becoming a loop.
 */
const CHAPTER_WALK_LIMIT = 100;

/** Upstream failure that is not a "not found" — pages render their error state for these. */
export class ApiRequestError extends Error {
  constructor(readonly status: number) {
    super(`Upstream request failed with ${status}`);
    this.name = "ApiRequestError";
  }
}

/**
 * Story detail is deliberately **not** cached in Next.
 *
 * A negative answer has to stay uncacheable: if a 404 were stored in the data cache, a draft
 * that a moderator publishes a second later would keep answering not-found for the whole cache
 * life. The backend already caches published stories in Redis and invalidates them on every
 * change, so this call is cheap and always truthful.
 */

/** Published story list plus the total match count the pager shows as "1–12 of 87". */
export async function getStoriesPage(query: StoriesQuery = {}): Promise<StoriesPage> {
  "use cache";
  cacheLife("minutes");
  cacheTag("stories");

  const { data, response } = await cachedServerApi.GET("/api/v1/stories", { params: { query } });
  if (!data) throw new ApiRequestError(response.status);

  const header = response.headers.get("x-total-count");
  const parsed = header === null ? Number.NaN : Number.parseInt(header, 10);
  return { stories: data, total: Number.isFinite(parsed) ? parsed : null };
}

/** Published story list. Cached; any story mutation invalidates every list (ADR-03). */
export async function getStories(query: StoriesQuery = {}): Promise<StoryListItem[]> {
  const { stories } = await getStoriesPage(query);
  return stories;
}

/**
 * One page is 100 rows because that is the API's maximum; the scan walks pages until the
 * catalogue ends or {@link CATALOGUE_SCAN_LIMIT} rows have been read.
 */
const CATALOGUE_PAGE_SIZE = 100;

/**
 * Where the scan stops. Five thousand published stories is far beyond the current catalogue; past
 * it the answer is reported as **incomplete** instead of taking minutes on a cache miss, and every
 * consumer of the coverage snapshot then fails open.
 */
const CATALOGUE_SCAN_LIMIT = 5_000;

export type CatalogueScan = {
  stories: StoryListItem[];
  /** `false` when the scan was capped: the list is a floor, not the whole catalogue. */
  complete: boolean;
};

/**
 * The whole published catalogue, read page by page.
 *
 * The taxonomy landing pages need to know how many stories a category or a tag actually carries,
 * and that number is **not** on `CategoryDto`/`TagDto` — adding it would change the frozen HTTP
 * contract (ADR-069). So the count is derived from the story list instead, which is already the
 * product's own source of truth for discovery.
 *
 * `"use cache"` with the `stories` tag: a visitor never pays for the walk, and every approval or
 * takedown expires it through `tagsToInvalidate`. The inner pages are cached separately, so a
 * catalogue that grows by one story re-reads only its last page.
 */
export async function getAllPublishedStories(): Promise<CatalogueScan> {
  "use cache";
  cacheLife("minutes");
  cacheTag("stories");

  const stories: StoryListItem[] = [];
  for (let skip = 0; skip < CATALOGUE_SCAN_LIMIT; skip += CATALOGUE_PAGE_SIZE) {
    const page = await getStoriesPage({
      sort: "newest",
      skip,
      limit: CATALOGUE_PAGE_SIZE,
    });
    stories.push(...page.stories);

    // A short page is the end of the list.
    if (page.stories.length < CATALOGUE_PAGE_SIZE) return { stories, complete: true };
    // The total also ends the walk when the catalogue is an exact multiple of the page size.
    if (page.total !== null && skip + page.stories.length >= page.total) {
      return { stories, complete: true };
    }
  }

  return { stories, complete: false };
}

/** Story detail; `null` means the backend answered 404 (the page then calls notFound()). */
export async function getStory(storyId: number): Promise<StoryDetail | null> {
  const { data, response } = await serverApi.GET("/api/v1/stories/{story_id}", {
    params: { path: { story_id: storyId } },
    cache: "no-store",
  });

  if (response.status === 404) return null;
  if (data) return data;
  throw new ApiRequestError(response.status);
}

/**
 * Chapter list (titles, prices, publish state) — the reader uses it for the paywall.
 * Uncached for the same reason as the story detail: "no chapters yet" must not be stored.
 *
 * Every page is fetched, not just the first (ADR-119): the API reports how many chapters the reader
 * can see, and a table of contents that stopped at 100 rows hid every later chapter from the story
 * page as well as from the proxy's existence check.
 */
export async function getChapters(storyId: number): Promise<ChapterListItem[]> {
  const chapters: ChapterListItem[] = [];
  for (let page = 0; page < CHAPTER_WALK_LIMIT; page += 1) {
    const { data, response } = await serverApi.GET("/api/v1/stories/{story_id}/chapters", {
      params: {
        path: { story_id: storyId },
        query: { limit: CHAPTER_PAGE_SIZE, skip: page * CHAPTER_PAGE_SIZE },
      },
      cache: "no-store",
    });

    if (response.status === 404) return [];
    if (!data) throw new ApiRequestError(response.status);
    chapters.push(...data);

    const total = Number.parseInt(response.headers.get("x-total-count") ?? "", 10);
    // A short page is the end of the list; a count that has been reached is also the end.
    if (data.length < CHAPTER_PAGE_SIZE) return chapters;
    if (Number.isFinite(total) && chapters.length >= total) return chapters;
  }
  return chapters;
}

export async function getCategories(): Promise<Category[]> {
  "use cache";
  cacheLife("hours");
  cacheTag("categories");

  const categories: Category[] = [];
  for (let skip = 0; ; skip += TAXONOMY_PAGE_SIZE) {
    const { data, response } = await cachedServerApi.GET("/api/v1/categories", {
      params: { query: { skip, limit: TAXONOMY_PAGE_SIZE } },
    });
    if (!data) throw new ApiRequestError(response.status);
    categories.push(...data);
    if (data.length < TAXONOMY_PAGE_SIZE) return categories;
  }
}

export async function getTags(): Promise<Tag[]> {
  "use cache";
  cacheLife("hours");
  cacheTag("tags");

  const tags: Tag[] = [];
  for (let skip = 0; ; skip += TAXONOMY_PAGE_SIZE) {
    const { data, response } = await cachedServerApi.GET("/api/v1/tags", {
      params: { query: { skip, limit: TAXONOMY_PAGE_SIZE } },
    });
    if (!data) throw new ApiRequestError(response.status);
    tags.push(...data);
    if (data.length < TAXONOMY_PAGE_SIZE) return tags;
  }
}

/** Public author profile. The role field is never rendered (BUG-010). */
export async function getAuthor(userId: number): Promise<AuthorProfile | null> {
  "use cache";
  cacheLife("hours");
  cacheTag(`author:${userId}`);

  const { data, response } = await cachedServerApi.GET("/api/v1/users/{user_id}", {
    params: { path: { user_id: userId } },
  });

  if (response.status === 404) return null;
  if (data) return data;
  throw new ApiRequestError(response.status);
}

/** Published stories of one author — the shelf on the public author page (ADR-137). */
export type AuthorStoriesQuery = {
  skip?: number;
  limit?: number;
  sort?: "newest" | "oldest" | "popular" | "most_read" | "most_liked";
};

export async function getAuthorStoriesPage(
  userId: number,
  query: AuthorStoriesQuery = {},
): Promise<StoriesPage> {
  "use cache";
  cacheLife("minutes");
  cacheTag("stories");
  cacheTag(`author:${userId}:stories`);

  const { data, response } = await cachedServerApi.GET("/api/v1/users/{user_id}/stories", {
    params: { path: { user_id: userId }, query },
  });

  if (response.status === 404) return { stories: [], total: null };
  if (data) {
    const header = response.headers.get("x-total-count");
    const parsed = header === null ? Number.NaN : Number.parseInt(header, 10);
    return { stories: data, total: Number.isFinite(parsed) ? parsed : null };
  }
  throw new ApiRequestError(response.status);
}

/**
 * What one placement's first-party answer was.
 *
 * Three states, and collapsing any two of them into "no ad" is a defect:
 *
 * - `creative` — our own campaign won the slot; render it.
 * - `suppressed` — the API answered **`204`**, meaning this viewer must not be advertised to at
 *   all: an active subscriber (`service/ads.rs` — "an active subscriber never receives ads") **or**
 *   the operator switched `ADS_ENABLED` off. Nothing may fill the slot, **including the
 *   third-party network**: a paywall that still shows network ads is not a paywall.
 * - `none` — a `200` with an empty list: no campaign happens to be eligible for this placement
 *   right now. That is exactly the state a third-party network exists to fill.
 */
export type AdSlotResult =
  { kind: "creative"; creative: AdCreative } | { kind: "suppressed" } | { kind: "none" };

/**
 * One ad for a placement. Deliberately **not** cached: `GET /ads` records an impression, and the
 * route distinguishes "no campaign" (`200 []`) from "do not advertise to this viewer" (`204`) —
 * see [`AdSlotResult`].
 */
export async function getAd(placement: string): Promise<AdSlotResult> {
  const { data, response } = await serverApi.GET("/api/v1/ads", {
    params: { query: { placement, limit: 1 } },
  });

  if (response.status === 204) return { kind: "suppressed" };

  const creative = data?.[0];
  return creative ? { kind: "creative", creative } : { kind: "none" };
}

/**
 * The configured network slots, keyed by placement.
 *
 * **Configuration, not a decision about a person.** Whether a given reader may be advertised to is
 * answered by `getAd` (`204`), and keeping the two apart is what lets this be cached: a cache that
 * held a per-viewer answer would show one reader's paywall state to another.
 *
 * The server builds every frame URL, so this returns absolute `https://` strings and the browser
 * never parses a zone id or assembles a URL — that is what makes switching networks a panel edit
 * (ADR-129).
 */
export async function getAdSlots(): Promise<Record<string, AdSlotConfig>> {
  "use cache";
  cacheLife("minutes");
  cacheTag("ads");

  const { data } = await cachedServerApi.GET("/api/v1/ads/slots", {});
  const slots: Record<string, AdSlotConfig> = {};
  for (const slot of data ?? []) slots[slot.location] = slot;
  return slots;
}
