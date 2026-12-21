import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { AdSlot } from "@/components/ads/ad-slot";
import { EmptyState } from "@/components/feedback/empty-state";
import { Pager } from "@/components/pagination/pager";
import { JsonLd } from "@/components/seo/json-ld";
import { SortChips } from "@/components/stories/sort-chips";
import { StoryGrid } from "@/components/story/story-grid";
import { PageHeader } from "@/components/ui/page-header";
import { getCategories, getStoriesPage } from "@/lib/api/catalog";
import { getPlacement } from "@/lib/ads/placements";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { PAGE_SIZE, parseSkip, parseSort, type RawSearchParams } from "@/lib/search-params";
import { categoryPath, pageMetadata } from "@/lib/seo";
import { breadcrumbList, type BreadcrumbEntry } from "@/lib/structured-data";
import { countFromTotal, isIndexableCount } from "@/lib/taxonomy-coverage";
import { categoryIntro } from "@/messages/seo/category-intros";

type Props = {
  params: Promise<{ slug: string }>;
  searchParams: Promise<RawSearchParams>;
};

/**
 * How many published stories this category carries, from the `X-Total-Count` header of one
 * single-row request. The number is authoritative — it comes from the same query the page lists —
 * so the index threshold does not depend on a catalogue-wide scan (G-09: there is no slug lookup
 * and no count on `CategoryDto`).
 */
async function categoryStoryCount(categoryId: number): Promise<number | null> {
  const { total } = await getStoriesPage({ category: [categoryId], limit: 1 });
  return countFromTotal(total);
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { slug } = await params;
  const categories = await getCategories();
  const category = categories.find((item) => item.slug === slug && item.is_active);

  // Resolved in the metadata phase so an unknown slug is a real `404`, not a 200 that renders the
  // not-found UI after the shell has streamed (the F-20 shape).
  if (!category) notFound();

  const count = await categoryStoryCount(category.id);
  const description =
    count === null
      ? t("seo.storiesDescription")
      : t("seo.categoryDescription", {
          name: category.name,
          count: formatNumber(count),
          stories: count === 1 ? t("seo.storyUnit") : t("seo.storiesUnit"),
        });

  return pageMetadata({
    title: t("seo.categoryTitle", { name: category.name }),
    description,
    path: categoryPath(category.slug),
    /**
     * A shelf with fewer than three published stories adds nothing a crawler cannot find on the
     * story pages themselves, so it stays out of the index — and comes back on its own the moment
     * a third story is published (`MIN_STORIES_FOR_INDEX`, `lib/taxonomy-coverage.ts`).
     */
    index: isIndexableCount(count),
    follow: true,
  });
}

/**
 * Category feed. There is no slug lookup endpoint (G-09), so the slug is resolved through the
 * cached category list; an unknown slug is a 404 rather than an empty page.
 */
export default async function CategoryPage({ params, searchParams }: Props) {
  const { slug } = await params;
  const rawParams = await searchParams;

  const categories = await getCategories();
  const category = categories.find((item) => item.slug === slug && item.is_active);
  if (!category) notFound();

  const skip = parseSkip(rawParams, PAGE_SIZE);
  const sort = parseSort(rawParams);
  const { stories, total } = await getStoriesPage({
    category: [category.id],
    sort,
    skip,
    limit: PAGE_SIZE,
  });
  const hasNext = stories.length === PAGE_SIZE;
  const countLabel =
    total === null
      ? null
      : t("stories.countLabel", {
          count: formatNumber(total),
          unit: total === 1 ? t("seo.storyUnit") : t("seo.storiesUnit"),
        });

  const intro = categoryIntro(category.slug);
  const trail: BreadcrumbEntry[] = [
    { name: t("nav.home"), path: "/" },
    { name: t("stories.title"), path: "/stories" },
    { name: category.name, path: categoryPath(category.slug) },
  ];

  return (
    <div className="mx-auto flex w-full max-w-7xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6 lg:px-8">
      {/* The trail in data form: same labels, same order as the visible breadcrumb below. */}
      <JsonLd data={breadcrumbList(trail)} />

      <PageHeader
        title={category.name}
        description={category.description ?? undefined}
        breadcrumb={trail.slice(1).map((entry) => ({ label: entry.name, href: entry.path }))}
      />

      {/* One <h1> per page: the category name above. The prose below is the second level. */}
      {intro ? (
        <section aria-labelledby="about-category" className="flex max-w-3xl flex-col gap-3">
          <h2 id="about-category" className="font-heading text-xl font-medium tracking-tight">
            {t("seo.aboutCategory", { name: category.name })}
          </h2>
          {intro.paragraphs.map((paragraph) => (
            <p
              key={paragraph.slice(0, 32)}
              className="text-sm leading-relaxed text-muted-foreground"
            >
              {paragraph}
            </p>
          ))}
        </section>
      ) : null}

      {stories.length > 0 ? (
        <>
          <div className="flex flex-wrap items-end justify-between gap-3">
            {countLabel ? (
              <span className="text-sm text-muted-foreground">{countLabel}</span>
            ) : (
              <span />
            )}
            <SortChips basePath={categoryPath(category.slug)} value={sort} />
          </div>
          <StoryGrid
            stories={stories}
            label={category.name}
            infeed={
              getPlacement("list_infeed")?.enabled
                ? {
                    after: 6,
                    node: <AdSlot placement="list_infeed" keywords={[category.slug]} />,
                  }
                : undefined
            }
          />
          {/* Above the pagination, never below it (ADR-133). */}
          <div className="flex justify-center">
            <AdSlot placement="list_bottom" keywords={[category.slug]} />
          </div>
          <Pager
            basePath={categoryPath(category.slug)}
            query={{ sort: sort === "newest" ? undefined : sort }}
            skip={skip}
            limit={PAGE_SIZE}
            hasNext={hasNext}
            total={total ?? undefined}
          />
        </>
      ) : (
        <EmptyState
          title={t("categoryPage.emptyTitle")}
          description={t("categoryPage.emptyDescription")}
          action={{ label: t("categoryPage.browseAll"), href: "/stories" }}
        />
      )}
    </div>
  );
}
