import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { AdSlot } from "@/components/ads/ad-slot";
import { EmptyState } from "@/components/feedback/empty-state";
import { Pager } from "@/components/pagination/pager";
import { JsonLd } from "@/components/seo/json-ld";
import { SortChips } from "@/components/stories/sort-chips";
import { StoryGrid } from "@/components/story/story-grid";
import { PageHeader } from "@/components/ui/page-header";
import { getStoriesPage, getTags } from "@/lib/api/catalog";
import { getPlacement } from "@/lib/ads/placements";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { PAGE_SIZE, parseSkip, parseSort, type RawSearchParams } from "@/lib/search-params";
import { pageMetadata, tagPath } from "@/lib/seo";
import { breadcrumbList, type BreadcrumbEntry } from "@/lib/structured-data";
import { countFromTotal, isIndexableCount } from "@/lib/taxonomy-coverage";

type Props = {
  params: Promise<{ slug: string }>;
  searchParams: Promise<RawSearchParams>;
};

/** Published stories behind one tag, from the `X-Total-Count` of a one-row request. */
async function tagStoryCount(slug: string): Promise<number | null> {
  const { total } = await getStoriesPage({ tag: slug, limit: 1 });
  return countFromTotal(total);
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { slug } = await params;
  const tags = await getTags();
  const tag = tags.find((item) => item.slug === slug && item.is_active);

  /**
   * `notFound()` here, not only in the page body: the metadata phase resolves before the shell
   * streams, so this is what makes an unknown tag a real `404` instead of a 200 that merely renders
   * the not-found UI (the F-20 shape). A missing tag is a soft 404 otherwise, and crawlers spend
   * budget on it forever.
   */
  if (!tag) notFound();

  const count = await tagStoryCount(tag.slug);
  const description =
    count === null
      ? t("seo.storiesDescription")
      : t("seo.tagDescription", {
          name: tag.name,
          count: formatNumber(count),
          stories: count === 1 ? t("seo.storyUnit") : t("seo.storiesUnit"),
        });

  return pageMetadata({
    title: t("seo.tagTitle", { name: tag.name }),
    description,
    path: tagPath(tag.slug),
    /** Same thin-listing rule as a category: three published stories or no index entry. */
    index: isIndexableCount(count),
    follow: true,
  });
}

/**
 * Tag feed. Tags are filtered straight through `GET /stories?tag=slug` (G-09). An unknown slug is
 * a real 404 — an empty page for a tag nobody created is a soft 404 and a crawl budget leak.
 */
export default async function TagPage({ params, searchParams }: Props) {
  const { slug } = await params;
  const rawParams = await searchParams;

  const tags = await getTags();
  const tag = tags.find((item) => item.slug === slug && item.is_active);
  if (!tag) notFound();

  const skip = parseSkip(rawParams, PAGE_SIZE);
  const sort = parseSort(rawParams);
  const { stories, total } = await getStoriesPage({ tag: tag.slug, sort, skip, limit: PAGE_SIZE });
  const countLabel =
    total === null
      ? null
      : t("stories.countLabel", {
          count: formatNumber(total),
          unit: total === 1 ? t("seo.storyUnit") : t("seo.storiesUnit"),
        });

  const trail: BreadcrumbEntry[] = [
    { name: t("nav.home"), path: "/" },
    { name: t("stories.title"), path: "/stories" },
    { name: tag.name, path: tagPath(tag.slug) },
  ];

  return (
    <div className="mx-auto flex w-full max-w-7xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6 lg:px-8">
      <JsonLd data={breadcrumbList(trail)} />

      <PageHeader
        title={`${t("tagPage.heading")} ${tag.name}`}
        breadcrumb={trail.slice(1).map((entry) => ({ label: entry.name, href: entry.path }))}
      />

      {stories.length > 0 ? (
        <>
          <div className="flex flex-wrap items-end justify-between gap-3">
            {countLabel ? (
              <span className="text-sm text-muted-foreground">{countLabel}</span>
            ) : (
              <span />
            )}
            <SortChips basePath={tagPath(tag.slug)} value={sort} />
          </div>
          <StoryGrid
            stories={stories}
            label={tag.name}
            infeed={
              getPlacement("list_infeed")?.enabled
                ? { after: 6, node: <AdSlot placement="list_infeed" keywords={[tag.slug]} /> }
                : undefined
            }
          />
          {/* Above the pagination, never below it (ADR-133). */}
          <div className="flex justify-center">
            <AdSlot placement="list_bottom" keywords={[tag.slug]} />
          </div>
          <Pager
            basePath={tagPath(tag.slug)}
            query={{ sort: sort === "newest" ? undefined : sort }}
            skip={skip}
            limit={PAGE_SIZE}
            hasNext={stories.length === PAGE_SIZE}
            total={total ?? undefined}
          />
        </>
      ) : (
        <EmptyState
          title={t("tagPage.emptyTitle")}
          description={t("tagPage.emptyDescription")}
          action={{ label: t("tagPage.browseAll"), href: "/stories" }}
        />
      )}
    </div>
  );
}
