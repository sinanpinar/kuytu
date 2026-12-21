import { ArrowLeftIcon } from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";
import { notFound, permanentRedirect } from "next/navigation";
import Markdown from "react-markdown";
import rehypeSanitize from "rehype-sanitize";

import { CommentSection } from "@/components/comments/comment-section";
import { ChapterNav } from "@/components/reader/chapter-nav";
import { ChapterToc } from "@/components/reader/chapter-toc";
import { AdSlot } from "@/components/ads/ad-slot";
import { ReaderStickyBand } from "@/components/ads/reader-sticky-band";
import { Paywall } from "@/components/reader/paywall";
import { ReaderSettings } from "@/components/reader/reader-settings";
import { ReaderTracker } from "@/components/reader/reader-tracker";
import { ReportDialog } from "@/components/reports/report-dialog";
import {
  getChapters,
  getStory,
  getAd,
  getAdSlots,
  type AdSlotConfig,
  type ChapterListItem,
} from "@/lib/api/catalog";
import {
  getPlacement,
  INARTICLE_AFTER_PARAGRAPH,
  MIN_PARAGRAPHS_FOR_INARTICLE,
} from "@/lib/ads/placements";
import { env } from "@/lib/env";
import { fetchChapterBody, getWalletBalance } from "@/lib/api/reader";
import { decodeAccessToken, readAccessToken } from "@/lib/auth/session";
import { formatNumber, formatWordCount } from "@/lib/format";
import { t } from "@/lib/i18n";
import { readerPath, slugify, storyPath } from "@/lib/paths";
import { noIndexMetadata, pageMetadata } from "@/lib/seo";

type Params = { storyId: string; slug: string; order: string };
type Props = { params: Promise<Params> };

function positiveInt(raw: string): number | null {
  const value = Number.parseInt(raw, 10);
  return Number.isFinite(value) && value > 0 ? value : null;
}

/**
 * Which chapters the search engines may index (ADR-093).
 *
 * `"all"` indexes every free chapter; `"first"` narrows it to the opening free chapter of each
 * story. The default is `"all"` because the fiction text is the only content on this site a query
 * can rank — a story page on its own carries a title, a blurb and a chapter list. The narrow
 * setting exists so the policy can be tightened in one line if scraping ever becomes a problem;
 * nothing else in the route has to change.
 *
 * A **locked** chapter is never indexed, at either setting: its body is the product.
 */
const INDEX_FREE_CHAPTERS: "all" | "first" = "all";

function chapterIsIndexable(chapter: ChapterListItem): boolean {
  if (!chapter.is_free) return false;
  if (INDEX_FREE_CHAPTERS === "all") return true;
  return chapter.ordering === 1;
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { storyId, order } = await params;
  const id = positiveInt(storyId);
  const ordering = positiveInt(order);
  const story = id ? await getStory(id) : null;
  const chapter =
    id && ordering ? (await getChapters(id)).find((item) => item.ordering === ordering) : null;

  if (!story || !chapter) {
    return noIndexMetadata(t("reader.notFoundTitle"), t("reader.notFoundDescription"), "/stories");
  }

  const path = readerPath(story.id, story.title, chapter.ordering);
  const title = `${chapter.title} — ${story.title}`;

  /**
   * A locked chapter keeps its body out of the index but keeps `follow`: the story page and the
   * neighbouring chapter links are exactly the path a crawler should continue on. Disallowing the
   * whole route in `robots.txt` would have hidden this directive from the crawler entirely, which
   * is why the route is crawlable and decides per page instead (ADR-093).
   */
  if (!chapterIsIndexable(chapter)) {
    return noIndexMetadata(title, t("reader.lockedDescription"), path, true);
  }

  return pageMetadata({
    title,
    description: t("seo.chapterDescription", {
      chapter: chapter.title,
      order: chapter.ordering,
      story: story.title,
      words: formatNumber(chapter.word_count),
    }),
    path,
    type: "article",
    publishedTime: chapter.created_at,
    image: { path: `/og/story/${story.id}`, alt: story.title },
  });
}

/**
 * Split the chapter body so the in-article unit can sit between two prose blocks.
 *
 * Blocks are separated by a blank line, which is where Markdown itself draws a paragraph boundary, so
 * the ad never lands inside a sentence or inside a list. Returns `null` for a chapter shorter than
 * `MIN_PARAGRAPHS_FOR_INARTICLE`: interrupting a short chapter is all cost and no revenue, and the
 * acceptance rule is that the first ad is never in the opening screen (ADR-133).
 *
 * One split point for both viewports. Rendering two units and hiding one with CSS would load both
 * frames, i.e. count two impressions for one reader — the reason this codebase refuses concealed
 * frames outright.
 */
function splitForInArticle(content: string): { before: string; after: string } | null {
  const blocks = content.split(/\n{2,}/);
  if (blocks.length < MIN_PARAGRAPHS_FOR_INARTICLE) return null;
  return {
    before: blocks.slice(0, INARTICLE_AFTER_PARAGRAPH).join("\n\n"),
    after: blocks.slice(INARTICLE_AFTER_PARAGRAPH).join("\n\n"),
  };
}

/**
 * The band's slot, or `undefined` when this viewer must not be advertised to.
 *
 * Kept out of the page body because it is a decision with two answers and an `await`: asking `getAd`
 * first means the subscriber/`ADS_ENABLED` suppression (`204`) covers the band too, which is the one
 * rule that must not be re-implemented per slot.
 */
async function readerBandSlot(): Promise<AdSlotConfig | undefined> {
  if (!getPlacement("reader_sticky")?.enabled) return undefined;
  const [decision, slots] = await Promise.all([getAd("reader_sticky"), getAdSlots()]);
  return decision.kind === "suppressed" ? undefined : slots["reader_sticky"];
}

/**
 * Reader. The chapter body is fetched per request because it depends on the session; a locked
 * chapter answers `402 CHAPTER_LOCKED` and is replaced by the paywall, never by an error page.
 */
export default async function ReaderPage({ params }: Props) {
  const { storyId, slug, order } = await params;
  const id = positiveInt(storyId);
  const ordering = positiveInt(order);
  if (!id || !ordering) notFound();

  const story = await getStory(id);
  if (!story) notFound();

  const chapters = await getChapters(id);
  const chapter = chapters.find((item) => item.ordering === ordering);
  if (!chapter) notFound();

  // The slug is cosmetic (ADR-05); keep the canonical reader URL (a permanent move).
  if (slug !== slugify(story.title)) {
    permanentRedirect(readerPath(story.id, story.title, chapter.ordering));
  }

  const token = await readAccessToken();
  const claims = token ? decodeAccessToken(token) : { userId: null, role: null };
  const authenticated = Boolean(token && claims.userId);

  const [result, balance] = await Promise.all([
    fetchChapterBody(id, chapter.id, token),
    token && authenticated ? getWalletBalance(token) : Promise.resolve(null),
  ]);

  if (result.kind === "missing") notFound();

  const readable = result.kind === "ok";
  const signedIn = authenticated && result.kind !== "unauthenticated";
  const canonical = readerPath(story.id, story.title, chapter.ordering);
  const loginHref = `/login?next=${encodeURIComponent(canonical)}`;

  const previous = chapters.find((item) => item.ordering === ordering - 1) ?? null;
  const next = chapters.find((item) => item.ordering === ordering + 1) ?? null;
  const progressPercent =
    chapters.length > 0 ? Math.min(100, Math.round((chapter.ordering / chapters.length) * 100)) : 0;

  // The auction's view of this page: the story's tags, then its categories. Never the chapter body.
  const adKeywords = [
    ...(story.tags ?? []).map((tag) => tag.name),
    ...(story.categories ?? []).map((category) => category.name),
  ];
  const inArticle =
    result.kind === "ok" && result.chapter.content
      ? splitForInArticle(result.chapter.content)
      : null;

  /**
   * The mobile band, when the operator opted in.
   *
   * `getAd` is asked first so a subscriber or `ADS_ENABLED=off` suppresses the band too — a `204`
   * means "do not advertise to this viewer", and that has to hold for every slot on the page, not
   * only the ones `AdSlot` renders. Off by default: `NEXT_PUBLIC_AD_STICKY` unset means no band.
   */
  const bandSlot = readable && env.AD_STICKY ? await readerBandSlot() : undefined;

  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6">
      {/* The reading chrome keeps the 3xl column; the chapter-end band below gets the wider column,
          because a 728×90 leaderboard is wider than the 68ch prose measure can ever be (ADR-143). */}
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-(--density-section)">
        {readable ? (
          <ReaderTracker
            storyId={story.id}
            storyTitle={story.title}
            chapterId={chapter.id}
            chapterOrder={chapter.ordering}
            chapterTitle={chapter.title}
            authenticated={signedIn}
          />
        ) : null}

        <header className="flex flex-col gap-3">
          <Link
            href={storyPath(story.id, story.title)}
            className="flex w-fit items-center gap-1 text-xs text-muted-foreground hover:text-foreground"
          >
            <ArrowLeftIcon aria-hidden="true" className="size-3" />
            {story.title}
          </Link>

          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1">
              <h1 className="font-heading text-2xl font-semibold tracking-tight text-balance">
                {chapter.title}
              </h1>
              <p className="text-xs text-muted-foreground">
                {t("reader.chapterOf", {
                  order: formatNumber(chapter.ordering),
                  total: formatNumber(chapters.length),
                })}{" "}
                · {formatWordCount(chapter.word_count)}
              </p>
            </div>
            <div className="flex items-center gap-1">
              <ReaderSettings />
              <ChapterToc
                storyId={story.id}
                storyTitle={story.title}
                chapters={chapters}
                currentOrder={chapter.ordering}
              />
              <ReportDialog
                storyId={story.id}
                chapterId={chapter.id}
                signedIn={signedIn}
                loginHref={loginHref}
              />
            </div>
          </div>

          {/* Where the reader is in the story: one segment per chapter, filled up to this one. */}
          <div
            role="progressbar"
            aria-valuemin={1}
            aria-valuemax={chapters.length}
            aria-valuenow={chapter.ordering}
            aria-label={t("reader.progressLabel")}
            className="h-1 w-full overflow-hidden rounded-full bg-muted"
          >
            <div
              className="h-full rounded-full bg-primary transition-[width] duration-300"
              style={{ width: `${progressPercent}%` }}
            />
          </div>
        </header>

        {readable ? (
          <article
            id="reader-article"
            className="mx-auto flex w-full max-w-[var(--reader-measure)] flex-col font-serif text-[length:var(--reader-font-size)] leading-[var(--reader-line-height)] [&_blockquote]:border-l-2 [&_blockquote]:border-border [&_blockquote]:pl-4 [&_blockquote]:text-muted-foreground [&_em]:italic [&_h2]:mt-6 [&_h2]:mb-3 [&_h2]:font-heading [&_h2]:text-xl [&_h3]:mt-5 [&_h3]:mb-2 [&_h3]:text-lg [&_hr]:my-6 [&_li]:ml-5 [&_li]:list-disc [&_p]:mb-4 [&_strong]:font-semibold"
          >
            {result.chapter.content ? (
              inArticle ? (
                <>
                  <Markdown rehypePlugins={[rehypeSanitize]}>{inArticle.before}</Markdown>
                  {/* Inside the reading measure, so the unit never widens the prose column. */}
                  <div className="my-(--density-gap) flex justify-center">
                    <AdSlot placement="reader_inarticle" keywords={adKeywords} />
                  </div>
                  <Markdown rehypePlugins={[rehypeSanitize]}>{inArticle.after}</Markdown>
                </>
              ) : (
                <Markdown rehypePlugins={[rehypeSanitize]}>{result.chapter.content}</Markdown>
              )
            ) : (
              <p className="text-muted-foreground">{t("reader.noBody")}</p>
            )}
          </article>
        ) : (
          <Paywall
            storyId={story.id}
            chapterId={chapter.id}
            price={chapter.price_coins}
            balance={balance}
            signedIn={signedIn}
            loginHref={loginHref}
          />
        )}
      </div>

      {/*
        The chapter-end band sits **between** the last paragraph and the chapter navigation, with a
        hairline above it: a reader who has finished the chapter is not interrupted mid-sentence, and
        the prev/next links stay reachable — the slot never covers them. Rendered only when the
        chapter is readable: advertising to somebody who hit a paywall buys nothing.

        It sits outside the 3xl reading column: a 728×90 leaderboard is wider than the 68ch prose
        measure, so inside it the wide tier could never be chosen. The slot measures its own
        container, so a phone still gets its 300×250 (ADR-133/143).
      */}
      {readable ? (
        <div className="flex w-full flex-col gap-(--density-gap) border-t border-border pt-(--density-gap)">
          <div className="flex justify-center">
            <AdSlot placement="reader_end" keywords={adKeywords} />
          </div>
        </div>
      ) : null}

      <div className="mx-auto flex w-full max-w-3xl flex-col gap-(--density-section)">
        <ChapterNav
          storyId={story.id}
          storyTitle={story.title}
          previous={previous ? { order: previous.ordering, title: previous.title } : null}
          next={next ? { order: next.ordering, title: next.title } : null}
        />

        {readable ? (
          <CommentSection
            storyId={story.id}
            chapterId={chapter.id}
            currentUserId={claims.userId}
            signedIn={signedIn}
            loginHref={loginHref}
          />
        ) : null}
      </div>

      {/* The mobile band: pinned to the bottom, dismissible, once per session, and off by default. */}
      {bandSlot ? <ReaderStickyBand slot={bandSlot} keywords={adKeywords} /> : null}
    </div>
  );
}
