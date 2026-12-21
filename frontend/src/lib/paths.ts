/**
 * URL building. Pure: no env, no cookies, so it can be unit-tested and imported anywhere.
 *
 * Content URLs carry the numeric id **and** a readable slug (ADR-05, see
 * `memory-bank/reference/frontend.md`): the id is the immutable lookup key, the slug is the
 * keyword-bearing half derived from the title. Keeping both in one builder means a rename never
 * breaks a link, and a scheme change is a single edit here.
 */
export function slugify(value: string): string {
  const slug = value
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/(^-|-$)+/g, "")
    .slice(0, 60);
  return slug || "story";
}

/**
 * Story URL: `/story/{id}/{slug}`. The id resolves the story; the slug is cosmetic and always
 * regenerated from the current title, so it can never go stale in our own links. `/story/{id}`
 * (a link without the slug) is a real 308 to this canonical form (`src/proxy.ts`).
 */
export function storyPath(storyId: number, slugSource: string): string {
  return `/story/${storyId}/${slugify(slugSource)}`;
}

/** Reader URLs carry the story id and the chapter order (1-based). */
export function readerPath(storyId: number, slugSource: string, order: number): string {
  return `/story/${storyId}/${slugify(slugSource)}/${order}`;
}

export function categoryPath(slug: string): string {
  return `/category/${slug}`;
}

export function tagPath(slug: string): string {
  return `/tag/${slug}`;
}

export function authorPath(userId: number, username: string): string {
  return `/author/${userId}/${slugify(username)}`;
}
