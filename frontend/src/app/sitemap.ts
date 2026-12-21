import type { MetadataRoute } from "next";
import { connection } from "next/server";

import { getAllPublishedStories, getAuthor, getCategories, getTags } from "@/lib/api/catalog";
import { LEGAL_DOCUMENTS } from "@/lib/legal/config";
import { LEGAL_PAGE_ORDER, LEGAL_PAGES } from "@/lib/legal/pages";
import { absoluteUrl, authorPath, categoryPath, storyPath, tagPath } from "@/lib/seo";
import { categoryIndexable, countTaxonomy, tagIndexable } from "@/lib/taxonomy-coverage";

/**
 * Only pages that answer 200 anonymously **and** are worth indexing are listed: home, stories, the
 * legal set, the categories and tags that carry at least three published stories, every published
 * story and every author profile with a published story.
 *
 * Reader URLs are **not** listed, and that is a deliberate cost decision (ADR-093). The chapter
 * list endpoint (`GET /stories/{id}/chapters`) returns the full body of every chapter — measured at
 * 33 KB for a three-chapter story — and it is uncached (`no-store`) on purpose, because a locked
 * body must never be stored. Walking it here would mean pulling the entire catalogue's text into
 * one sitemap request. Discovery does not need it: the story page renders the chapter list and the
 * table of contents, so a crawler reaches every free chapter through an in-link, and each of those
 * chapters publishes its own canonical URL. Adding them to the sitemap becomes worthwhile once a
 * chapter list without `content` exists in the API; that is a contract change, not a sitemap tweak.
 *
 * The story walk is `getAllPublishedStories`, not a single page: the previous version stopped at
 * the API's 100-row cap, so everything published after the hundredth story was missing from the
 * sitemap while still being linked from the catalogue.
 */
/**
 * An upper bound on how many author profiles one sitemap resolves. The request is per-author and
 * cached, but a runaway catalogue must not turn the sitemap into hundreds of upstream calls.
 */
const SITEMAP_AUTHOR_LIMIT = 500;

export default async function sitemap(): Promise<MetadataRoute.Sitemap> {
  // Generated per request: the story list is database content, and `docker compose build`
  // must not depend on a running API (connection() opts the route out of prerendering).
  await connection();

  // The legal set is static content, so it is listed even when the catalogue call fails: a
  // regulator or a payment provider has to be able to find these pages at any time.
  const legalUpdated = new Date(`${LEGAL_DOCUMENTS.updated}T00:00:00Z`);
  const legalEntries: MetadataRoute.Sitemap = LEGAL_PAGE_ORDER.map((id) => ({
    url: absoluteUrl(LEGAL_PAGES[id].path),
    lastModified: legalUpdated,
    changeFrequency: "yearly",
    priority: LEGAL_PAGES[id].priority,
  }));

  const staticEntries: MetadataRoute.Sitemap = [
    { url: absoluteUrl("/"), changeFrequency: "daily", priority: 1 },
    { url: absoluteUrl("/stories"), changeFrequency: "daily", priority: 0.8 },
    ...legalEntries,
    // The complaint form is public and indexable; it is not one of the six documents.
    {
      url: absoluteUrl("/copyright"),
      lastModified: legalUpdated,
      changeFrequency: "yearly",
      priority: 0.3,
    },
  ];

  // The catalogue calls can fail (a transient API outage, or a 429 while the shared server-side
  // bucket is busy). `robots.txt` points crawlers here, so the route must never answer 500/empty:
  // it degrades to the static entries instead of dropping the whole sitemap for the crawler.
  let scan: Awaited<ReturnType<typeof getAllPublishedStories>>;
  let categories: Awaited<ReturnType<typeof getCategories>>;
  let tags: Awaited<ReturnType<typeof getTags>>;
  try {
    [scan, categories, tags] = await Promise.all([
      getAllPublishedStories(),
      getCategories(),
      getTags(),
    ]);
  } catch {
    return staticEntries;
  }

  const coverage = countTaxonomy(scan.stories, scan.complete);

  /** Latest publication date per taxonomy id — the most honest `lastmod` a list row can give. */
  const lastByCategory = new Map<number, string>();
  const lastByTag = new Map<number, string>();
  const bump = (map: Map<number, string>, id: number, date: string) => {
    const previous = map.get(id);
    if (!previous || date > previous) map.set(id, date);
  };
  for (const story of scan.stories) {
    for (const category of story.categories ?? []) {
      bump(lastByCategory, category.id, story.created_at);
    }
    for (const tag of story.tags ?? []) bump(lastByTag, tag.id, story.created_at);
  }

  // The list is ordered newest first, so the first row is the freshest publication on the site.
  const newestStory = scan.stories[0];
  const homeLastModified = newestStory ? new Date(newestStory.created_at) : undefined;

  const datedStatics: MetadataRoute.Sitemap = homeLastModified
    ? staticEntries.map((entry) =>
        entry.priority === 1 || entry.url.endsWith("/stories")
          ? { ...entry, lastModified: homeLastModified }
          : entry,
      )
    : staticEntries;

  const categoryEntries: MetadataRoute.Sitemap = categories
    .filter((category) => categoryIndexable(coverage, category.id))
    .map((category) => {
      const last = lastByCategory.get(category.id);
      return {
        url: absoluteUrl(categoryPath(category.slug)),
        ...(last ? { lastModified: new Date(last) } : {}),
        changeFrequency: "weekly",
        priority: 0.7,
      };
    });

  const tagEntries: MetadataRoute.Sitemap = tags
    .filter((tag) => tagIndexable(coverage, tag.id))
    .map((tag) => {
      const last = lastByTag.get(tag.id);
      return {
        url: absoluteUrl(tagPath(tag.slug)),
        ...(last ? { lastModified: new Date(last) } : {}),
        changeFrequency: "weekly",
        priority: 0.4,
      };
    });

  const storyEntries: MetadataRoute.Sitemap = scan.stories.map((story) => ({
    url: absoluteUrl(storyPath(story.id, story.title)),
    lastModified: new Date(story.created_at),
    changeFrequency: "weekly",
    priority: 0.8,
  }));

  /**
   * Author profiles, one per published author.
   *
   * A profile URL needs the username, which `StoryListDto` does not carry, so it is resolved
   * through the cached `getAuthor` (`hours`). `allSettled` rather than `all`: one profile that
   * fails to resolve must not drop the whole sitemap, exactly like the catalogue failure above.
   * `lastmod` is the author's newest publication, never a made-up date.
   */
  const authorIds = [...new Set(scan.stories.map((story) => story.author_id))].slice(
    0,
    SITEMAP_AUTHOR_LIMIT,
  );
  const authorProfiles = await Promise.allSettled(authorIds.map((id) => getAuthor(id)));
  const newestByAuthor = new Map<number, string>();
  for (const story of scan.stories) {
    const previous = newestByAuthor.get(story.author_id);
    if (!previous || story.created_at > previous) {
      newestByAuthor.set(story.author_id, story.created_at);
    }
  }

  const authorEntries: MetadataRoute.Sitemap = authorProfiles.flatMap((result) => {
    if (result.status !== "fulfilled" || !result.value) return [];
    const author = result.value;
    const last = newestByAuthor.get(author.id);
    return [
      {
        url: absoluteUrl(authorPath(author.id, author.username)),
        ...(last ? { lastModified: new Date(last) } : {}),
        changeFrequency: "weekly",
        priority: 0.5,
      },
    ];
  });

  return [...datedStatics, ...categoryEntries, ...tagEntries, ...storyEntries, ...authorEntries];
}
