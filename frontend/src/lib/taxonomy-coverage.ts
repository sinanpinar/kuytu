/**
 * Which taxonomy landing pages deserve an index entry.
 *
 * A category or tag page with one story is a duplicate of that story's own page with no added
 * information — the classic thin listing. The rule here is a **count threshold**, and it is
 * evaluated per page rather than frozen at build time, so a page joins the index the moment its
 * third story is published and leaves it if the catalogue shrinks.
 *
 * Fail-open on purpose: when the count cannot be known (the catalogue scan was capped, or the API
 * answered nothing) a page stays indexable. Hiding a real page because a counter failed costs more
 * than indexing a thin one, and the sitemap is regenerated on the next request.
 *
 * Pure: no fetch, no cache, no env — so the rule is unit-testable and the same function serves the
 * page metadata and the sitemap.
 */

import type { StoryListItem } from "@/lib/api/catalog";

/** A landing page needs at least this many published stories to be worth an index entry. */
export const MIN_STORIES_FOR_INDEX = 3;

/**
 * How many stories one taxonomy item carries, plus whether the scan that produced the numbers saw
 * the whole catalogue.
 */
export type TaxonomyCoverage = {
  /** Category id → published story count. */
  categories: ReadonlyMap<number, number>;
  /** Tag id → published story count. */
  tags: ReadonlyMap<number, number>;
  /** `false` when the scan hit its cap (or failed): counts are a floor, not the truth. */
  complete: boolean;
};

export const EMPTY_COVERAGE: TaxonomyCoverage = {
  categories: new Map(),
  tags: new Map(),
  complete: false,
};

/** Count published stories per category and per tag in one pass over a story list page. */
export function countTaxonomy(stories: StoryListItem[], complete = true): TaxonomyCoverage {
  const categories = new Map<number, number>();
  const tags = new Map<number, number>();
  const bump = (map: Map<number, number>, id: number) => map.set(id, (map.get(id) ?? 0) + 1);

  for (const story of stories) {
    for (const category of story.categories ?? []) bump(categories, category.id);
    for (const tag of story.tags ?? []) bump(tags, tag.id);
  }

  return { categories, tags, complete };
}

/** Count for one taxonomy id; `null` when the scan did not see it (or saw only part of the catalogue). */
function lookup(map: ReadonlyMap<number, number>, id: number, complete: boolean): number | null {
  if (!complete) return null;
  return map.get(id) ?? 0;
}

/**
 * May this taxonomy page be indexed?
 *
 * `null` means "unknown" and lets the page through; a known count below the threshold does not.
 */
export function isIndexableCount(count: number | null): boolean {
  if (count === null) return true;
  return count >= MIN_STORIES_FOR_INDEX;
}

/** Category indexability from a coverage snapshot. */
export function categoryIndexable(coverage: TaxonomyCoverage, id: number): boolean {
  return isIndexableCount(lookup(coverage.categories, id, coverage.complete));
}

/** Tag indexability from a coverage snapshot. */
export function tagIndexable(coverage: TaxonomyCoverage, id: number): boolean {
  return isIndexableCount(lookup(coverage.tags, id, coverage.complete));
}

/**
 * Category id → count, for a page that already knows the total (`X-Total-Count` on its own list).
 *
 * The taxonomy page does not need the whole catalogue: its own filtered request answers the exact
 * number, which is authoritative even when a scan elsewhere was capped.
 */
export function countFromTotal(total: number | null): number | null {
  if (total === null) return null;
  return Number.isFinite(total) ? total : null;
}

/**
 * Does this category carry at least one published story?
 *
 * Used where the question is only "is there anything behind this link" — the home page's category
 * chips. A link to an empty shelf is a dead end for a reader and a thin page for a crawler; an
 * unknown count still links, because hiding a real shelf costs more than one extra click.
 */
export function categoryHasStories(coverage: TaxonomyCoverage, id: number): boolean {
  const count = lookup(coverage.categories, id, coverage.complete);
  return count === null || count >= 1;
}
