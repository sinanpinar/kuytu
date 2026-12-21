/**
 * The placement registry — where an ad may appear, and how it behaves.
 *
 * **No zone ids, no URLs.** Provider, zone and the frame URL are a *slot's* configuration and live in
 * the database, edited in Admin → Advertising; the server builds the `src` and the client merely
 * renders it (ADR-129). Writing a zone id here would put a second source of truth in the tree, make a
 * zone change a rebuild, and leak vendor identifiers into a public bundle.
 *
 * What belongs here is the part the server cannot know: which surface a slot belongs to, whether it
 * may render at all, where the tags come from, and the reader rule for the in-article unit.
 *
 * `enabled: false` means the slot never renders. That is how a placement with no vendored format yet
 * is parked: a native recommendation widget is script-based and would widen `script-src`, so the two
 * in-feed placements stay off until that work is done (ADR-133). A disabled slot renders nothing —
 * not an empty box — so a parked placement is invisible rather than broken.
 */

/** Every placement a page may pass to `<AdSlot placement=…>`. */
export type PlacementId =
  | "home_hero"
  | "home_infeed"
  | "list_infeed"
  | "list_bottom"
  | "story_sidebar"
  | "footer"
  | "reader_inarticle"
  | "reader_end"
  | "reader_sticky";

export type AdSlot = {
  /** The key a page passes, and the `location` the server resolves a zone for. */
  id: PlacementId;
  location: string;
  /** Fallback tags when a page has no story or category of its own. */
  keywords?: readonly string[];
  enabled: boolean;
};

/**
 * Three things this registry deliberately does **not** carry, because each was once a field that
 * nothing read and every value of which was a lie (ADR-142): the network (`provider` — it is the
 * placement row's business, ADR-129), `lazy` (every slot is mounted by `NetworkSlot`'s
 * `IntersectionObserver`), and a `minViewport` floor (`reader_sticky` is the phone band and the
 * band's own breakpoint decides). A field a component does not read is a comment that can rot.
 */

/** The home page's own tags: it has no single story and no category. */
export const HOME_KEYWORDS = ["fiction", "short-stories", "serial-fiction"] as const;

export const PLACEMENTS: Record<PlacementId, AdSlot> = {
  // Home: a leaderboard under the hero, then an in-feed unit after the third card.
  home_hero: {
    id: "home_hero",
    location: "home_hero",
    keywords: HOME_KEYWORDS,
    enabled: true,
  },
  home_infeed: {
    // Native recommendation widget — parked: script-based, and the CSP refuses vendor scripts in our
    // origin on purpose (ADR-124/125/126).
    id: "home_infeed",
    location: "home_infeed",
    enabled: false,
  },
  // List surfaces: an in-feed unit after the sixth card, a band above the pagination.
  list_infeed: {
    id: "list_infeed",
    location: "list_infeed",
    enabled: false,
  },
  list_bottom: {
    id: "list_bottom",
    location: "list_bottom",
    enabled: true,
  },
  // Story detail: the sticky rail beside the chapters.
  story_sidebar: {
    id: "story_sidebar",
    location: "story_sidebar",
    enabled: true,
  },
  // The footer band. Renders on the home page and the story page bottoms, and steps down
  // 900 → 728 → 300 by measurement (ADR-135). It carries no zone here: the operator owns them.
  footer: {
    id: "footer",
    location: "footer",
    enabled: true,
  },
  // Chapter reader: inside the prose and between the article and the chapter navigation.
  reader_inarticle: {
    id: "reader_inarticle",
    location: "reader_inarticle",
    enabled: true,
  },
  reader_end: {
    id: "reader_end",
    location: "reader_end",
    enabled: true,
  },
  reader_sticky: {
    // The zone exists now (`6119810`, 300×50), so this is on — but the reader renders it only when
    // `NEXT_PUBLIC_AD_STICKY=1`, and it is the one placement with a dismiss button and a
    // once-per-session rule. Off by default is an environment value, not this flag.
    id: "reader_sticky",
    location: "reader_sticky",
    enabled: true,
  },
};

/** The registry row for a placement, or `null` for a name this build does not know. */
export function getPlacement(id: string): AdSlot | null {
  return (PLACEMENTS as Record<string, AdSlot>)[id] ?? null;
}

/** Never render the in-article unit in a chapter with fewer paragraphs than this. */
export const MIN_PARAGRAPHS_FOR_INARTICLE = 10;

/** Which paragraph the in-article unit follows. Kept to one number so it stays one rule. */
export const INARTICLE_AFTER_PARAGRAPH = 3;

/** A tag longer than this is noise to an auction, and the vendor caps the list anyway. */
const MAX_KEYWORD_LENGTH = 20;

/** ExoClick reads at most ten tags per request. */
const MAX_KEYWORDS = 10;

/**
 * Normalise a tag or category name into the shape a `tags` parameter may carry: lower case,
 * `a-z0-9-`, at most 20 characters.
 *
 * An empty result is dropped rather than sent — `tags=,,` is a malformed request, not an empty one.
 */
export function sanitizeKeyword(value: string): string {
  return value
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, MAX_KEYWORD_LENGTH)
    .replace(/-+$/g, "");
}

/**
 * Clean a page's tags for the auction: deduplicated, front-truncated at ten, empties removed, and in
 * the order they were given (a story's own tags before its category, so the more specific one
 * survives the cap).
 *
 * Only tags and category names ever reach this function. A story's body text is never a keyword: it
 * is the product, it is unbounded, and sending it would tell the vendor what a reader bought.
 */
export function sanitizeKeywords(values: readonly (string | null | undefined)[]): string[] {
  const out: string[] = [];
  for (const value of values) {
    if (!value) continue;
    const cleaned = sanitizeKeyword(value);
    if (!cleaned || out.includes(cleaned)) continue;
    out.push(cleaned);
    if (out.length === MAX_KEYWORDS) break;
  }
  return out;
}

/**
 * Append `&tags=k1,k2` to a frame URL the server built.
 *
 * The path, the zone and the size stay exactly as the server assembled them; only the query string
 * grows, which is the vendor's documented way of telling an auction what the page is about. A URL
 * that already carries `tags` is returned untouched, so a slot cannot end up with two.
 */
export function withTags(src: string, keywords: readonly string[] | undefined): string {
  const tags = sanitizeKeywords(keywords ?? []);
  if (tags.length === 0 || /[?&]tags=/.test(src)) return src;
  const separator = src.includes("?") ? "&" : "?";
  return `${src}${separator}tags=${encodeURIComponent(tags.join(","))}`;
}
