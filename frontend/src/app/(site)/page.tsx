import { ArrowUpRightIcon } from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";
import { connection } from "next/server";

import { AdSlot } from "@/components/ads/ad-slot";
import { EmptyState } from "@/components/feedback/empty-state";
import { ContinueReading } from "@/components/home/continue-reading";
import { StoryRail } from "@/components/home/story-rail";
import { Badge } from "@/components/ui/badge";
import { buttonVariants } from "@/components/ui/button";
import { getAllPublishedStories, getCategories, getStories } from "@/lib/api/catalog";
import { getPlacement, HOME_KEYWORDS } from "@/lib/ads/placements";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { categoryPath, pageMetadata } from "@/lib/seo";
import { categoryHasStories, countTaxonomy } from "@/lib/taxonomy-coverage";
import { cn } from "@/lib/utils";

export async function generateMetadata(): Promise<Metadata> {
  return pageMetadata({
    title: t("seo.homeTitle"),
    description: t("seo.homeDescription"),
    path: "/",
  });
}

/** How many cards each rail shows. */
const RAIL_SIZE = 6;

/**
 * Home: a hero, the two readership rails (most read, most liked) beside the newest shelf, the
 * category index and the ad bands.
 *
 * The rails are independent lenses on the same catalogue — the same story may be the newest and
 * the most read, and hiding it from one rail would mean a "Most read" shelf that stops filling
 * until six newer stories with views exist (ADR-136). Each rail reports its own order.
 */
export default async function HomePage() {
  // Rendered per request: the rails are database content, and `docker compose build` must not
  // need a running API. The catalog functions stay cached (ADR-03), so this is still cheap.
  await connection();

  const [latest, mostRead, mostLiked, categories, scan] = await Promise.all([
    getStories({ sort: "newest", limit: RAIL_SIZE }),
    getStories({ sort: "most_read", limit: RAIL_SIZE }),
    getStories({ sort: "most_liked", limit: RAIL_SIZE }),
    getCategories(),
    getAllPublishedStories(),
  ]);

  // Only shelves with something behind them are linked; an empty category is a dead end.
  const coverage = countTaxonomy(scan.stories, scan.complete);
  const linkedCategories = categories.filter((category) =>
    categoryHasStories(coverage, category.id),
  );
  const summary = scan.complete
    ? t("home.catalogueSummary", {
        stories: formatNumber(scan.stories.length),
        categories: formatNumber(linkedCategories.length),
      })
    : t("home.catalogueSummaryUnknown");

  return (
    <div className="mx-auto flex w-full max-w-7xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6 lg:px-8">
      <section className="relative overflow-hidden rounded-2xl border border-border bg-card px-6 py-10 sm:px-10 sm:py-14">
        <div
          aria-hidden="true"
          className="pointer-events-none absolute -top-24 -right-16 size-72 rounded-full bg-primary/10 blur-3xl"
        />
        <div className="relative flex max-w-2xl flex-col gap-(--density-stack)">
          <Badge variant="outline" className="w-fit">
            {t("app.tagline")}
          </Badge>
          <h1 className="font-heading text-3xl font-semibold tracking-tight text-balance sm:text-4xl">
            {t("home.title")}
          </h1>
          <p className="text-base leading-relaxed text-muted-foreground">{t("home.lead")}</p>
          <div className="flex flex-wrap items-center gap-3">
            <Link href="/stories" className={cn(buttonVariants({ size: "lg" }))}>
              {t("home.primaryAction")}
            </Link>
            {linkedCategories.length > 0 ? (
              <Link
                href="#categories"
                className={cn(buttonVariants({ variant: "outline", size: "lg" }))}
              >
                {t("home.secondaryAction")}
              </Link>
            ) : null}
          </div>
          <p className="text-xs text-muted-foreground">{summary}</p>
        </div>
      </section>

      {/* One band under the hero, before the shelves — never inside a content block. */}
      <div className="flex justify-center">
        <AdSlot placement="home_hero" />
      </div>

      <ContinueReading />

      {linkedCategories.length > 0 ? (
        <section id="categories" className="flex scroll-mt-24 flex-col gap-(--density-gap)">
          <div className="flex flex-wrap items-end justify-between gap-3">
            <div>
              <h2 className="font-heading text-xl font-medium tracking-tight">
                {t("home.categoriesTitle")}
              </h2>
              <p className="text-sm text-muted-foreground">{t("home.categoriesSubtitle")}</p>
            </div>
            <Link href="/stories" className="text-sm text-primary underline underline-offset-4">
              {t("home.viewAll")}
            </Link>
          </div>
          <ul className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4">
            {linkedCategories.map((category) => (
              <li key={category.id}>
                <Link
                  href={categoryPath(category.slug)}
                  className="flex h-full items-center justify-between gap-2 rounded-xl border border-border bg-card px-3 py-2.5 text-sm transition-colors hover:border-primary/40 hover:bg-muted/50"
                >
                  <span className="truncate">{category.name}</span>
                  <ArrowUpRightIcon
                    aria-hidden="true"
                    className="size-3.5 shrink-0 text-muted-foreground"
                  />
                </Link>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {latest.length > 0 ? (
        <StoryRail
          title={t("home.latestTitle")}
          subtitle={t("home.latestSubtitle")}
          href="/stories"
          stories={latest}
          label={t("home.latestTitle")}
          infeed={
            // The registry is the switch: a parked in-feed placement contributes no row at all,
            // rather than an empty grid cell (ADR-133).
            getPlacement("home_infeed")?.enabled
              ? { after: 3, node: <AdSlot placement="home_infeed" /> }
              : undefined
          }
        />
      ) : (
        <EmptyState title={t("home.emptyLatest")} description={t("stories.emptyDescription")} />
      )}

      <StoryRail
        title={t("home.mostReadTitle")}
        subtitle={t("home.mostReadSubtitle")}
        href="/stories?sort=most_read"
        stories={mostRead}
        label={t("home.mostReadTitle")}
        ranked
      />

      <StoryRail
        title={t("home.mostLikedTitle")}
        subtitle={t("home.mostLikedSubtitle")}
        href="/stories?sort=most_liked"
        stories={mostLiked}
        label={t("home.mostLikedTitle")}
        ranked
      />

      {/* The footer band: 900 → 728 → 300 by measurement, at the very bottom of the page (ADR-135). */}
      <div className="flex justify-center">
        <AdSlot placement="footer" keywords={HOME_KEYWORDS} />
      </div>
    </div>
  );
}
