import {
  BookOpenIcon,
  BookmarkIcon,
  ClockIcon,
  EyeIcon,
  FileTextIcon,
  HeartIcon,
  ListIcon,
} from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";
import { notFound, permanentRedirect } from "next/navigation";
import type { ReactNode } from "react";

import { AdSlot } from "@/components/ads/ad-slot";
import { JsonLd } from "@/components/seo/json-ld";
import { SocialActions } from "@/components/social/social-actions";
import { AiBadge } from "@/components/story/ai-badge";
import { ChapterList } from "@/components/story/chapter-list";
import { StoryGrid } from "@/components/story/story-grid";
import { Badge } from "@/components/ui/badge";
import { Breadcrumbs } from "@/components/ui/breadcrumbs";
import { buttonVariants } from "@/components/ui/button";
import { getAuthor, getChapters, getStories, getStory } from "@/lib/api/catalog";
import { fetchStorySocialState } from "@/lib/api/social";
import { readAccessToken } from "@/lib/auth/session";
import { formatDate, formatNumber, formatWordCount, readingMinutes } from "@/lib/format";
import { t } from "@/lib/i18n";
import { readerPath } from "@/lib/paths";
import { authorPath, categoryPath, pageMetadata, slugify, storyPath, tagPath } from "@/lib/seo";
import { storyStructuredData, type BreadcrumbEntry } from "@/lib/structured-data";
import { cn } from "@/lib/utils";

type Params = { storyId: string; slug: string };
type Props = { params: Promise<Params> };

/** How many neighbours the "more in this category" rail shows. */
const RELATED_LIMIT = 3;

/**
 * A story description shorter than this is topped up with the factual sentence below: a snippet
 * with four words in it ranks for nothing, and most authors write one line.
 */
const MIN_DESCRIPTION_LENGTH = 70;

function parseStoryId(raw: string): number | null {
  const id = Number.parseInt(raw, 10);
  return Number.isFinite(id) && id > 0 ? id : null;
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { storyId } = await params;
  const id = parseStoryId(storyId);
  const story = id ? await getStory(id) : null;

  /**
   * A story id that does not resolve is answered **before** rendering, by `src/proxy.ts`, through
   * `lib/content/exists` — a streamed page cannot turn a missing record into a `404`, because the
   * shell (and its status line) is already sent by the time this function's `notFound()` runs. The
   * call below still protects the case where the API answers during rendering but not during the
   * proxy's own check (a transient outage), and it keeps the page correct on its own.
   */
  if (!story) notFound();

  const primaryCategory = story.categories?.[0]?.name;
  /**
   * The author's own description is the best snippet — it is unique and written for the story. When
   * it is too short to fill a result snippet, a factual sentence is appended (category, length, how
   * the catalogue works) instead of shipping a bare 30-character description. The chapter count is
   * deliberately absent: it is not on `StoryDto`, and fetching it here would double the uncached
   * calls this page makes.
   */
  const authorDescription = story.description?.trim() ?? "";
  const composed = t("seo.storyDescription", {
    category: primaryCategory ?? t("stories.title"),
  });
  // Join on a full stop unless the author already ended their sentence.
  const separator = /[.!?]$/.test(authorDescription) ? " " : ". ";
  const description =
    authorDescription.length >= MIN_DESCRIPTION_LENGTH
      ? authorDescription
      : authorDescription
        ? `${authorDescription}${separator}${composed}`
        : composed;

  return pageMetadata({
    title: story.title,
    description,
    path: storyPath(story.id, story.title),
    type: "article",
    publishedTime: story.published_at ?? story.created_at,
    modifiedTime: story.updated_at,
    image: { path: `/og/story/${story.id}`, alt: story.title },
  });
}

/** Story detail: metadata, chapter list with prices and the social island (neutral, G-13). */
export default async function StoryPage({ params }: Props) {
  const { storyId, slug } = await params;
  const id = parseStoryId(storyId);
  if (!id) notFound();

  const story = await getStory(id);
  if (!story) notFound();

  // The slug is cosmetic (ADR-05); a stale one is a permanent move to the canonical URL.
  if (slug !== slugify(story.title)) {
    permanentRedirect(storyPath(story.id, story.title));
  }

  const token = await readAccessToken();
  const [chapters, author, social] = await Promise.all([
    getChapters(id),
    getAuthor(story.author_id),
    fetchStorySocialState(id, token),
  ]);
  const tags = story.tags ?? [];
  const categories = story.categories ?? [];
  const primaryCategory = categories[0] ?? null;
  const canonicalPath = storyPath(story.id, story.title);
  const loginHref = `/login?next=${encodeURIComponent(canonicalPath)}`;
  const firstChapter = chapters.find((chapter) => !chapter.is_in_review) ?? null;
  const chapterSummary = t("stories.countLabel", {
    count: formatNumber(chapters.length),
    unit: chapters.length === 1 ? t("seo.chapterUnit") : t("seo.chaptersUnit"),
  });

  /**
   * The visible trail and the `BreadcrumbList` are the same array: a crawler that reads one must
   * find exactly what a reader sees. The category stop only appears when the story has one.
   */
  const trail: BreadcrumbEntry[] = [
    { name: t("nav.home"), path: "/" },
    { name: t("stories.title"), path: "/stories" },
    ...(primaryCategory
      ? [{ name: primaryCategory.name, path: categoryPath(primaryCategory.slug) }]
      : []),
    { name: story.title, path: canonicalPath },
  ];

  /**
   * Neighbours for the "more like this" rail, the current story excluded — the in-link that lets a
   * crawler walk the catalogue instead of stopping on one page.
   *
   * A story whose category has nothing else falls back to the newest titles, and the heading says
   * so: showing "More in Fantasy" above stories from other shelves would be a lie in a link.
   */
  const categoryRelated = primaryCategory
    ? (await getStories({ category: [primaryCategory.id], limit: RELATED_LIMIT + 1 })).filter(
        (item) => item.id !== story.id,
      )
    : [];
  const relatedInCategory = categoryRelated.length > 0;
  const relatedPool = relatedInCategory
    ? categoryRelated
    : (await getStories({ sort: "newest", limit: RELATED_LIMIT + 1 })).filter(
        (item) => item.id !== story.id,
      );
  const related = relatedPool.slice(0, RELATED_LIMIT);
  const relatedHeading =
    relatedInCategory && primaryCategory
      ? t("seo.relatedTitle", { name: primaryCategory.name })
      : t("seo.relatedFallbackTitle");

  const jsonLd = storyStructuredData({
    title: story.title,
    description: story.description,
    path: canonicalPath,
    published: story.published_at ?? story.created_at,
    modified: story.updated_at,
    wordCount: story.word_count,
    author: author
      ? {
          name: author.display_name ?? author.username,
          path: authorPath(author.id, author.username),
        }
      : null,
    genres: categories.map((category) => category.name),
    keywords: tags.map((tag) => tag.name),
    chapters: chapters.map((chapter) => ({
      title: chapter.title,
      order: chapter.ordering,
      isFree: chapter.is_free,
    })),
    breadcrumb: trail,
  });

  return (
    <div className="mx-auto w-full max-w-7xl px-4 py-(--density-section) sm:px-6 lg:px-8">
      <JsonLd data={jsonLd} />

      {/*
        Two columns from `lg` up: the reading column, then a rail that holds the ad. Below `lg` the
        same grid collapses to a single column and the rail simply follows the chapters — which is
        why the ad is **never** hidden with CSS: a frame the browser lays out but the stylesheet
        conceals still loads and still counts as an impression (ADR-126/127).

        The rail is **328 px, not 300**: a 300×250 creative needs 300 px of content box, and the card
        around it spends 12 px of padding and 1 px of border on each side — 326 px, rounded up so a
        subpixel layout cannot land on 299 and make the slot fall back for no visible reason. Below
        that width the slot renders the narrow box instead of squeezing a banner.
      */}
      <div className="flex flex-col gap-(--density-section) lg:grid lg:grid-cols-[minmax(0,1fr)_328px] lg:items-start lg:gap-10">
        <div className="flex min-w-0 flex-col gap-(--density-section)">
          <article className="flex max-w-3xl flex-col gap-(--density-stack)">
            <Breadcrumbs items={trail.map((entry) => ({ label: entry.name, href: entry.path }))} />
            <div className="flex flex-wrap items-center gap-2">
              {story.is_ai_generated ? <AiBadge /> : null}
              {(story.categories ?? []).map((category) => (
                <Badge key={category.id} variant="outline">
                  <Link href={categoryPath(category.slug)}>{category.name}</Link>
                </Badge>
              ))}
            </div>

            {tags.length > 0 ? (
              <div className="flex flex-wrap items-center gap-1">
                <span className="text-xs text-muted-foreground">{t("story.tagsLabel")}:</span>
                {tags.map((tag) => (
                  // The whole chip is the link: a wrapping badge leaves dead padding that a
                  // pointer (and Playwright) can hit without following the anchor.
                  <Badge
                    key={tag.id}
                    variant="secondary"
                    className="text-xs font-normal"
                    render={<Link href={tagPath(tag.slug)} />}
                  >
                    {tag.name}
                  </Badge>
                ))}
              </div>
            ) : null}

            <h1 className="font-heading text-3xl font-semibold tracking-tight text-balance break-words">
              {story.title}
            </h1>

            {author ? (
              <p className="text-sm text-muted-foreground">
                {t("story.byAuthor")}{" "}
                <Link
                  href={authorPath(author.id, author.username)}
                  className="text-primary underline underline-offset-4"
                >
                  {author.display_name ?? author.username}
                </Link>
              </p>
            ) : null}

            <p className="text-base leading-relaxed text-muted-foreground">
              {story.description ?? t("story.noDescription")}
            </p>

            <dl className="grid grid-cols-2 gap-(--density-gap) text-sm sm:grid-cols-3 lg:grid-cols-6">
              <StoryStat
                icon={<EyeIcon aria-hidden="true" className="size-3.5" />}
                label={t("story.viewsLabel")}
                value={formatNumber(story.view_count)}
              />
              <StoryStat
                icon={<HeartIcon aria-hidden="true" className="size-3.5" />}
                label={t("story.likesLabel")}
                value={formatNumber(story.like_count)}
              />
              <StoryStat
                icon={<BookmarkIcon aria-hidden="true" className="size-3.5" />}
                label={t("story.favoritesLabel")}
                value={formatNumber(story.favorite_count)}
              />
              <StoryStat
                icon={<ListIcon aria-hidden="true" className="size-3.5" />}
                label={t("story.chapterCountLabel")}
                value={formatNumber(chapters.length)}
              />
              <StoryStat
                icon={<FileTextIcon aria-hidden="true" className="size-3.5" />}
                label={t("story.wordsLabel")}
                value={formatWordCount(story.word_count)}
              />
              <StoryStat
                icon={<ClockIcon aria-hidden="true" className="size-3.5" />}
                label={t("story.readingTimeLabel")}
                value={`${formatNumber(readingMinutes(story.word_count))} ${t("story.minutes")}`}
              />
            </dl>

            <p className="text-xs text-muted-foreground">
              {t("story.publishedOn")} {formatDate(story.published_at ?? story.created_at)}
            </p>

            <SocialActions
              storyId={story.id}
              authorId={story.author_id}
              signedIn={social.signedIn}
              initial={social.state}
              loginHref={loginHref}
            />
          </article>

          <section className="flex max-w-3xl flex-col gap-(--density-gap)">
            <div className="flex flex-wrap items-end justify-between gap-3">
              <div>
                <h2 className="font-heading text-xl font-medium tracking-tight">
                  {t("story.chaptersTitle")}
                </h2>
                <p className="text-sm text-muted-foreground">{chapterSummary}</p>
              </div>
              {firstChapter ? (
                <Link
                  href={readerPath(story.id, story.title, firstChapter.ordering)}
                  className={cn(buttonVariants({ size: "sm" }))}
                >
                  <BookOpenIcon aria-hidden="true" className="size-4" />
                  {t("story.startReading")}
                </Link>
              ) : null}
            </div>
            <ChapterList storyId={story.id} storyTitle={story.title} chapters={chapters} />
          </section>
        </div>

        {/* Sticky on a wide screen so the rail stays beside the text rather than scrolling away. */}
        <div className="lg:sticky lg:top-24">
          {/* The story's own tags first, then its category: the more specific signal survives the
              ten-tag cap. Body text is never a keyword (ADR-133). */}
          <AdSlot
            placement="story_sidebar"
            keywords={[...tags.map((tag) => tag.name), ...categories.map((c) => c.name)]}
          />
        </div>
      </div>

      {related.length > 0 ? (
        <section
          aria-labelledby="related-stories"
          className="mt-(--density-section) flex flex-col gap-(--density-gap)"
        >
          <div className="flex flex-wrap items-end justify-between gap-3">
            <h2 id="related-stories" className="font-heading text-xl font-medium tracking-tight">
              {relatedHeading}
            </h2>
            <Link
              href={
                relatedInCategory && primaryCategory
                  ? categoryPath(primaryCategory.slug)
                  : "/stories"
              }
              className="text-sm text-primary underline underline-offset-4"
            >
              {t("home.viewAll")}
            </Link>
          </div>
          <StoryGrid stories={related} label={relatedHeading} />
        </section>
      ) : null}

      {/* The footer band: 900 → 728 → 300 by measurement, at the very bottom of the story (ADR-135). */}
      <div className="mt-(--density-section) flex justify-center">
        <AdSlot
          placement="footer"
          keywords={[...tags.map((tag) => tag.name), ...categories.map((c) => c.name)]}
        />
      </div>
    </div>
  );
}

/** One cell of the story's fact strip: an icon, a label and a value. */
function StoryStat({ icon, label, value }: { icon: ReactNode; label: string; value: string }) {
  return (
    <div className="flex flex-col gap-0.5 rounded-lg border border-border/70 bg-card px-3 py-2">
      <dt className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
        {icon}
        {label}
      </dt>
      <dd className="font-medium tabular-nums">{value}</dd>
    </div>
  );
}
