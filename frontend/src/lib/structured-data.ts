/**
 * JSON-LD builders for the public pages.
 *
 * Two rules hold for every block here:
 *
 * 1. **It mirrors the page.** A `BreadcrumbList` is built from the same array that renders the
 *    visible trail, and a `CreativeWork` describes what the reader actually sees. Structured data
 *    that disagrees with the page is a manual action waiting to happen.
 * 2. **It advertises no content.** The platform is text-only; no block carries a chapter body, a
 *    cover image or an excerpt, only titles, counts, dates and classification.
 *
 * `isAccessibleForFree` is set per node rather than once: the story page itself is free (metadata,
 * chapter list, author), while a paid chapter is not. That is the honest paywall signal, and it
 * never touches the paywall itself — the reader still decides access.
 *
 * Every block is rendered through `components/seo/json-ld.tsx`, which escapes `<` and carries the
 * request nonce the CSP requires.
 */

import { env } from "@/lib/env";
import { absoluteUrl } from "@/lib/seo";

/** The site graph node declared once in the root layout; pages link to it instead of repeating it. */
const WEBSITE_ID = { "@id": `${env.NEXT_PUBLIC_SITE_URL}/#website` };

/** One stop on a visible trail. The label is the text the reader sees, the path the href. */
export type BreadcrumbEntry = { name: string; path: string };

/** `BreadcrumbList` for a trail. Position is 1-based, as the vocabulary requires. */
export function breadcrumbList(entries: BreadcrumbEntry[]): Record<string, unknown> {
  return {
    "@context": "https://schema.org",
    "@type": "BreadcrumbList",
    itemListElement: entries.map((entry, index) => ({
      "@type": "ListItem",
      position: index + 1,
      name: entry.name,
      item: absoluteUrl(entry.path),
    })),
  };
}

/** A chapter as the story page describes it: title, position and whether it is free to read. */
export type ChapterStructuredData = {
  title: string;
  order: number;
  isFree: boolean;
};

export type StoryStructuredDataInput = {
  title: string;
  description?: string | null;
  /** Canonical story path (`/story/{id}/{slug}`). */
  path: string;
  published?: string | null;
  modified?: string | null;
  wordCount: number;
  author?: { name: string; path: string } | null;
  /** Category names, emitted as `genre`. */
  genres: string[];
  /** Tag names, emitted as a comma-separated `keywords`. */
  keywords: string[];
  chapters: ChapterStructuredData[];
  /** The visible trail; the same array renders `Breadcrumbs`. */
  breadcrumb: BreadcrumbEntry[];
};

/** A public author profile as the page renders it: the name, the handle and what it says about itself. */
export type AuthorStructuredDataInput = {
  /** `display_name ?? username` — the text the heading shows. */
  name: string;
  username: string;
  /** Canonical author path (`/author/{id}/{username}`). */
  path: string;
  biography?: string | null;
  /** ISO date the account was created; the page prints it as "Joined …". */
  joined?: string | null;
};

/**
 * The author page graph: a `ProfilePage` whose `mainEntity` is the `Person`.
 *
 * `ProfilePage` is the type Google documents for an author/about page, and it needs the person as
 * `mainEntity` rather than as a loose top-level node — a bare `Person` on a page with a byline is
 * ambiguous. The person carries the same name the heading renders and the same joined date the
 * page prints, so the data and the visible page agree (the rule at the top of this file).
 */
export function authorStructuredData(input: AuthorStructuredDataInput): Record<string, unknown> {
  const id = absoluteUrl(input.path);
  const personId = `${id}#person`;

  return {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "ProfilePage",
        "@id": `${id}#profile`,
        url: id,
        name: input.name,
        inLanguage: "en",
        isPartOf: WEBSITE_ID,
        mainEntity: { "@id": personId },
      },
      {
        "@type": "Person",
        "@id": personId,
        name: input.name,
        alternateName: input.username,
        url: id,
        ...(input.biography ? { description: input.biography } : {}),
        ...(input.joined ? { dateCreated: input.joined } : {}),
      },
    ],
  };
}

/**
 * The story page graph: the work itself plus its trail.
 *
 * `Book` is the precise type and a `CreativeWork` subtype, so both are declared — a consumer that
 * looks for `CreativeWork` (the Article family does) and one that looks for `Book` are served.
 */
export function storyStructuredData(input: StoryStructuredDataInput): Record<string, unknown> {
  const id = absoluteUrl(input.path);

  const work: Record<string, unknown> = {
    "@type": ["Book", "CreativeWork"],
    "@id": `${id}#work`,
    url: id,
    name: input.title,
    inLanguage: "en",
    bookFormat: "https://schema.org/EBook",
    /** Ties the work to the site node the root layout publishes, instead of restating it. */
    isPartOf: WEBSITE_ID,
    /** The detail page is public: it carries the description, the chapter list and the author. */
    isAccessibleForFree: true,
    wordCount: input.wordCount,
    ...(input.description ? { description: input.description } : {}),
    ...(input.published ? { datePublished: input.published } : {}),
    ...(input.modified ? { dateModified: input.modified } : {}),
    ...(input.genres.length > 0 ? { genre: input.genres } : {}),
    ...(input.keywords.length > 0 ? { keywords: input.keywords.join(", ") } : {}),
    ...(input.author
      ? {
          author: {
            "@type": "Person",
            name: input.author.name,
            url: absoluteUrl(input.author.path),
          },
        }
      : {}),
    publisher: { "@type": "Organization", name: "Kuytu", url: absoluteUrl("/") },
    /** One node per chapter, each carrying its own access flag — the paywall in data. */
    ...(input.chapters.length > 0
      ? {
          hasPart: input.chapters.map((chapter) => ({
            "@type": "Chapter",
            name: chapter.title,
            position: chapter.order,
            isAccessibleForFree: chapter.isFree,
          })),
        }
      : {}),
  };

  return {
    "@context": "https://schema.org",
    "@graph": [
      work,
      {
        "@type": "BreadcrumbList",
        itemListElement: input.breadcrumb.map((entry, index) => ({
          "@type": "ListItem",
          position: index + 1,
          name: entry.name,
          item: absoluteUrl(entry.path),
        })),
      },
    ],
  };
}
