import type { Metadata } from "next";

import { env } from "@/lib/env";
import { t } from "@/lib/i18n";

const SITE_NAME = t("app.name");

/** The suffix the root layout's title template appends: `%s — Kuytu`. */
const BRAND_SUFFIX = ` — ${SITE_NAME}`;

/** A `<title>` longer than this is cut in a result snippet, so it is never generated longer. */
export const TITLE_MAX_LENGTH = 60;

/** A meta description longer than this is cut by the engine; the clamp keeps the sentence whole. */
export const DESCRIPTION_MAX_LENGTH = 155;

export function absoluteUrl(path: string): string {
  return new URL(path, env.NEXT_PUBLIC_SITE_URL).toString();
}

/**
 * Collapse whitespace and cut to `max` characters on a word boundary, ending in an ellipsis.
 *
 * Every title and description in this file goes through it: a story description written by an
 * author can be a paragraph, and a truncated sentence without the ellipsis reads like a bug in the
 * snippet. The ellipsis is part of the budget, so the result never exceeds `max`.
 */
export function clampText(value: string, max: number): string {
  const normalized = value.replace(/\s+/g, " ").trim();
  if (normalized.length <= max) return normalized;
  if (max <= 1) return normalized.slice(0, Math.max(max, 0));

  const slice = normalized.slice(0, max - 1);
  const lastSpace = slice.lastIndexOf(" ");
  // Only break on a space when that does not throw away most of the sentence.
  const head = lastSpace > max * 0.6 ? slice.slice(0, lastSpace) : slice;
  return `${head.replace(/[\s,;:.—–-]+$/, "")}…`;
}

/** The page part of a title, clamped so the brand suffix still fits inside {@link TITLE_MAX_LENGTH}. */
export function pageTitle(value: string): string {
  return clampText(value, TITLE_MAX_LENGTH - BRAND_SUFFIX.length);
}

/** Alias so a page can say what it means: a description is clamped to the snippet width. */
export function pageDescription(value: string): string {
  return clampText(value, DESCRIPTION_MAX_LENGTH);
}

type PageMetaInput = {
  title: string;
  description: string;
  /** Canonical path, always query-free unless the page is paginated. */
  path: string;
  index?: boolean;
  follow?: boolean;
  type?: "website" | "article";
  /** ISO date the content was published. Only meaningful with `type: "article"`. */
  publishedTime?: string;
  /** ISO date the content last changed. Only meaningful with `type: "article"`. */
  modifiedTime?: string;
  /**
   * The share card this page points at. Defaults to the site card at `/og/site`; a story page
   * passes its own `/og/story/{id}`. Set explicitly rather than through the `opengraph-image` file
   * convention, because that convention is dropped as soon as a route defines `openGraph` — which
   * every page here does.
   */
  image?: { path: string; alt?: string };
};

/** The site-wide share card every page falls back to. */
export const DEFAULT_OG_IMAGE_PATH = "/og/site";
export const OG_IMAGE_WIDTH = 1200;
export const OG_IMAGE_HEIGHT = 630;

/**
 * One metadata builder for every page: canonical URL, robots, Open Graph, Twitter and the share
 * card.
 * `metadataBase` comes from the root layout, so `alternates.canonical` can be a path.
 *
 * The title and the description are clamped here rather than at each call site, so no page can
 * ship a 90-character title by accident. The Open Graph and Twitter copies use the clamped values
 * too — a share card and a snippet must say the same thing.
 */
export function pageMetadata({
  title,
  description,
  path,
  index = true,
  follow = true,
  type = "website",
  publishedTime,
  modifiedTime,
  image,
}: PageMetaInput): Metadata {
  const safeTitle = pageTitle(title);
  const safeDescription = pageDescription(description);
  const imagePath = image?.path ?? DEFAULT_OG_IMAGE_PATH;
  const imageAlt = image?.alt ?? `${SITE_NAME} — ${t("app.tagline")}`;

  return {
    title: safeTitle,
    description: safeDescription,
    alternates: { canonical: path },
    robots: { index, follow },
    openGraph: {
      type,
      locale: "en_US",
      siteName: SITE_NAME,
      title: safeTitle,
      description: safeDescription,
      url: path,
      images: [
        {
          url: imagePath,
          width: OG_IMAGE_WIDTH,
          height: OG_IMAGE_HEIGHT,
          alt: imageAlt,
        },
      ],
      ...(type === "article"
        ? {
            article: {
              ...(publishedTime ? { publishedTime } : {}),
              ...(modifiedTime ? { modifiedTime } : {}),
            },
          }
        : {}),
    },
    twitter: {
      card: "summary_large_image",
      title: safeTitle,
      description: safeDescription,
      images: [{ url: imagePath, alt: imageAlt }],
    },
  };
}

/**
 * A dated, indexable document page — the legal set.
 *
 * `article` rather than `website` because the page carries a version and a publication date, and a
 * crawler reads those two fields to decide whether the copy it has is current.
 */
export function legalPageMetadata({
  title,
  description,
  path,
  published,
  modified,
}: {
  title: string;
  description: string;
  path: string;
  published: string;
  modified: string;
}): Metadata {
  return pageMetadata({
    title,
    description,
    path,
    type: "article",
    publishedTime: published,
    modifiedTime: modified,
  });
}

/**
 * Pages that must never be indexed (search, auth, private areas, errors).
 *
 * `follow` defaults to `false` because most of these are dead ends — a search result page or a
 * missing chapter has nothing worth crawling onwards. A *locked* chapter passes `true`: its body
 * must stay out of the index, but its links (the story page, the neighbouring chapters) are the
 * path a crawler should keep walking (ADR-093).
 */
export function noIndexMetadata(
  title: string,
  description: string,
  path: string,
  follow = false,
): Metadata {
  return pageMetadata({ title, description, path, index: false, follow });
}

// Path builders live in `lib/paths.ts` (pure, no env) so they can be unit-tested.
export { authorPath, categoryPath, slugify, storyPath, tagPath } from "@/lib/paths";
