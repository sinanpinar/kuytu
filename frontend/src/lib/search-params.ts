/** URL search-param parsing shared by the discovery routes. Pure and unit-tested. */

export type RawSearchParams = Record<string, string | string[] | undefined>;

export const PAGE_SIZE = 12;
export type SortOrder = "newest" | "oldest" | "popular" | "most_read" | "most_liked";

const SORTS: readonly SortOrder[] = ["newest", "oldest", "popular", "most_read", "most_liked"];

/** A story may be filtered by at most three categories; extra values are ignored. */
export const MAX_FILTER_CATEGORIES = 3;

export function firstValue(value: string | string[] | undefined): string | undefined {
  if (Array.isArray(value)) return value[0];
  return value;
}

/**
 * The category ids on the query string, deduplicated and capped at three (ADR-136).
 *
 * The backend AND-s the ids: `?category=1&category=2` means "carries both". An unparseable value
 * is dropped rather than sent — the API would answer 422 for it and the page would show an empty
 * catalogue instead of the filter mistake.
 */
export function parseCategories(params: RawSearchParams): number[] {
  const raw = params.category;
  const values = Array.isArray(raw) ? raw : raw ? [raw] : [];
  const ids: number[] = [];
  for (const value of values) {
    const parsed = Number.parseInt(value, 10);
    if (Number.isFinite(parsed) && parsed > 0 && !ids.includes(parsed)) {
      ids.push(parsed);
    }
    if (ids.length >= MAX_FILTER_CATEGORIES) break;
  }
  return ids;
}

export function parseSort(params: RawSearchParams): SortOrder {
  const sortRaw = firstValue(params.sort);
  return SORTS.find((candidate) => candidate === sortRaw) ?? "newest";
}

export function parseFilters(params: RawSearchParams): {
  q?: string;
  sort: SortOrder;
  categories: number[];
} {
  const q = firstValue(params.q)?.trim();
  const sort = parseSort(params);
  const categories = parseCategories(params);

  return {
    ...(q ? { q } : {}),
    sort,
    categories,
  };
}

/**
 * `skip` is clamped to a non-negative multiple of the page size.
 *
 * `pageSize` is **required** on purpose (ADR-114). The default used to be `PAGE_SIZE` (12), which
 * was right for the catalogue and wrong everywhere else: `/moderation` pages by 25 and `/wallet`
 * by 20, so `skip=25` was rounded down to 24 and the second page repeated a row. A caller that has
 * to name its size cannot inherit somebody else's.
 */
export function parseSkip(params: RawSearchParams, pageSize: number): number {
  const raw = Number.parseInt(firstValue(params.skip) ?? "0", 10);
  if (!Number.isFinite(raw) || raw <= 0) return 0;
  return Math.floor(raw / pageSize) * pageSize;
}

/** The discovery state, as URLs carry it. */
export type StoriesQueryState = {
  q?: string;
  sort?: SortOrder;
  categories?: number[];
  skip?: number;
};

/**
 * A discovery URL from a filter state. Defaults are omitted, so the plain catalogue is `/stories`
 * and a shared link stays short; `category` repeats (one value per id) because the API AND-s them.
 */
export function storiesHref(basePath: string, state: StoriesQueryState): string {
  const params = new URLSearchParams();
  if (state.q) params.set("q", state.q);
  if (state.sort && state.sort !== "newest") params.set("sort", state.sort);
  for (const id of state.categories ?? []) params.append("category", String(id));
  if (state.skip) params.set("skip", String(state.skip));
  const search = params.toString();
  return search ? `${basePath}?${search}` : basePath;
}

/** Query object for the pager and the sort links: search value, order and category filter. */
export function filterQuery(
  params: RawSearchParams,
): Record<string, string | string[] | undefined> {
  const query: Record<string, string | string[] | undefined> = {
    q: firstValue(params.q)?.trim(),
    sort: firstValue(params.sort),
  };
  const categories = parseCategories(params);
  if (categories.length > 0) query.category = categories.map(String);
  return query;
}

/**
 * A `?a=1&b=2` string for a set of filter links, or `""` when nothing is left.
 *
 * Every staff list builds its chips out of the current query minus the one value being toggled, so
 * an empty value has to mean "this filter is off" rather than `?x=` (which the API would read as a
 * filter on the empty string).
 */
export function buildQueryString(params: Record<string, string | undefined>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value) search.set(key, value);
  }
  const result = search.toString();
  return result ? `?${result}` : "";
}
