import { XIcon } from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";

import { AdSlot } from "@/components/ads/ad-slot";
import { EmptyState } from "@/components/feedback/empty-state";
import { Pager } from "@/components/pagination/pager";
import { CategoryFilter } from "@/components/stories/category-filter";
import { SortChips } from "@/components/stories/sort-chips";
import { StorySearch } from "@/components/stories/story-search";
import { StoryGrid } from "@/components/story/story-grid";
import { Badge } from "@/components/ui/badge";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { getCategories, getStoriesPage } from "@/lib/api/catalog";
import { getPlacement } from "@/lib/ads/placements";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import {
  PAGE_SIZE,
  filterQuery,
  parseFilters,
  parseSkip,
  storiesHref,
  type RawSearchParams,
} from "@/lib/search-params";
import { pageMetadata } from "@/lib/seo";
import { sortLabel } from "@/lib/sort-options";

type Props = { searchParams: Promise<RawSearchParams> };

export async function generateMetadata({ searchParams }: Props): Promise<Metadata> {
  const params = await searchParams;
  const { q } = parseFilters(params);
  const skip = parseSkip(params, PAGE_SIZE);

  /**
   * Three states, one rule each:
   *
   * - a search result list is personalised and unbounded → `noindex, nofollow`;
   * - page 2 and beyond repeat page 1 → `noindex, follow`, canonical back to `/stories`;
   * - the plain catalogue is the landing page and carries the search-facing copy.
   */
  if (q) {
    return pageMetadata({
      title: `${t("stories.resultsTitle")}: ${q}`,
      description: t("stories.description"),
      path: "/stories",
      index: false,
      follow: false,
    });
  }

  if (skip > 0) {
    return pageMetadata({
      title: `${t("seo.storiesTitle")} · ${t("pagination.label")} ${Math.floor(skip / PAGE_SIZE) + 1}`,
      description: t("seo.storiesDescription"),
      path: "/stories",
      index: false,
      follow: true,
    });
  }

  return pageMetadata({
    title: t("seo.storiesTitle"),
    description: t("seo.storiesDescription"),
    path: "/stories",
  });
}

/**
 * Discovery: one search box over titles, descriptions, categories and tags, an order chip row and
 * a category filter (at most three, AND-ed). The URL is the state, so a result set is shareable
 * and the back button works; the category and tag landing pages keep their own routes.
 */
export default async function StoriesPage({ searchParams }: Props) {
  const params = await searchParams;
  const { q, sort, categories } = parseFilters(params);
  const skip = parseSkip(params, PAGE_SIZE);

  const [{ stories, total }, allCategories] = await Promise.all([
    getStoriesPage({
      q,
      sort,
      ...(categories.length > 0 ? { category: categories } : {}),
      skip,
      limit: PAGE_SIZE,
    }),
    getCategories(),
  ]);

  const filterableCategories = allCategories.filter((category) => category.is_active);
  const selectedCategories = categories
    .map((id) => filterableCategories.find((category) => category.id === id))
    .filter((category): category is (typeof filterableCategories)[number] => Boolean(category));

  const filtered = Boolean(q) || selectedCategories.length > 0;
  const hasNext = stories.length === PAGE_SIZE;
  // A hand-edited or stale `skip` can land past the last page; say so instead of pretending the
  // catalogue is empty.
  const pastLastPage = stories.length === 0 && skip > 0;
  const firstPageHref = storiesHref("/stories", { q, sort, categories });
  const range =
    total === null
      ? null
      : t("stories.rangeLabel")
          .replace("{from}", formatNumber(skip + 1))
          .replace("{to}", formatNumber(skip + stories.length))
          .replace("{total}", formatNumber(total));

  return (
    <div className="mx-auto flex w-full max-w-7xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6 lg:px-8">
      <PageHeader title={t("stories.title")} description={t("stories.description")} />

      <SectionCard>
        <div className="flex flex-col gap-(--density-gap)">
          <StorySearch query={q} sort={sort} categories={categories} />
          <div className="border-t border-border pt-(--density-gap)">
            <SortChips basePath="/stories" value={sort} q={q} categories={categories} />
          </div>
          <CategoryFilter
            categories={filterableCategories}
            selected={categories}
            q={q}
            sort={sort}
          />
        </div>
      </SectionCard>

      <section className="flex flex-col gap-(--density-gap)">
        <div className="flex flex-col gap-1">
          <h2 className="font-heading text-lg font-medium tracking-tight">
            {q ? `${t("stories.resultsFor")} “${q}”` : t("stories.resultsTitle")}
          </h2>
          {stories.length > 0 ? (
            <span className="text-xs text-muted-foreground">
              {range ? `${range} · ${sortLabel(sort)}` : sortLabel(sort)}
            </span>
          ) : null}
        </div>

        {filtered ? (
          <div className="flex flex-wrap items-center gap-2">
            {q ? (
              <Badge
                variant="secondary"
                className="h-7 gap-1 px-2.5 text-xs font-normal"
                render={
                  <Link
                    href={storiesHref("/stories", { sort, categories })}
                    aria-label={t("stories.filters.removeFilter", { name: q })}
                  />
                }
              >
                {q}
                <XIcon aria-hidden="true" />
              </Badge>
            ) : null}
            {selectedCategories.map((category) => (
              <Badge
                key={category.id}
                variant="secondary"
                className="h-7 gap-1 px-2.5 text-xs font-normal"
                render={
                  <Link
                    href={storiesHref("/stories", {
                      q,
                      sort,
                      categories: categories.filter((id) => id !== category.id),
                    })}
                    aria-label={t("stories.filters.removeFilter", { name: category.name })}
                  />
                }
              >
                {category.name}
                <XIcon aria-hidden="true" />
              </Badge>
            ))}
            <Link
              href={storiesHref("/stories", { sort })}
              className="text-xs text-muted-foreground underline underline-offset-4 hover:text-foreground"
            >
              {t("stories.filters.clearFilters")}
            </Link>
          </div>
        ) : null}

        {stories.length > 0 ? (
          <>
            <StoryGrid
              stories={stories}
              label={t("stories.resultsTitle")}
              infeed={
                // Parked native in-feed unit: the registry decides, so a disabled placement leaves
                // no empty grid row (ADR-133).
                getPlacement("list_infeed")?.enabled
                  ? { after: 6, node: <AdSlot placement="list_infeed" /> }
                  : undefined
              }
            />
            {/* Above the pagination, never below it: the pager is the last thing a reader reaches. */}
            <div className="flex justify-center">
              <AdSlot placement="list_bottom" keywords={q ? [q] : undefined} />
            </div>
            <Pager
              basePath="/stories"
              query={filterQuery(params)}
              skip={skip}
              limit={PAGE_SIZE}
              hasNext={hasNext}
              total={total ?? undefined}
            />
          </>
        ) : (
          <EmptyState
            title={
              pastLastPage
                ? t("stories.noPageTitle")
                : filtered
                  ? t("stories.noMatchTitle")
                  : t("stories.emptyTitle")
            }
            description={
              pastLastPage
                ? t("stories.noPageDescription")
                : filtered
                  ? t("stories.noMatchDescription")
                  : t("stories.emptyDescription")
            }
            action={
              pastLastPage
                ? { label: t("stories.firstPage"), href: firstPageHref }
                : filtered
                  ? { label: t("stories.search.clear"), href: storiesHref("/stories", { sort }) }
                  : undefined
            }
          />
        )}
      </section>
    </div>
  );
}
