import { ChevronDownIcon, SlidersHorizontalIcon } from "lucide-react";
import Link from "next/link";

import { CategoryPicker } from "@/components/stories/category-picker";
import { Button } from "@/components/ui/button";
import type { Category } from "@/lib/api/catalog";
import { t } from "@/lib/i18n";
import { storiesHref, type SortOrder } from "@/lib/search-params";

type Props = {
  categories: Category[];
  selected: number[];
  q?: string;
  sort: SortOrder;
};

/**
 * Category filter for the discovery page: a plain GET form over `?category=` (repeated, at most
 * three), so the result is shareable and works without JavaScript. The summary line states how
 * many categories are applied and the panel opens itself while a filter is active.
 *
 * Search and order ride along as hidden inputs — a GET form submits only its own fields, so
 * without them applying a category filter would silently drop the reader's query.
 */
export function CategoryFilter({ categories, selected, q, sort }: Props) {
  if (categories.length === 0) return null;
  const hasSelection = selected.length > 0;
  // Clearing the categories keeps the reader's search and order.
  const clearLink = storiesHref("/stories", { q, sort });

  return (
    <details className="group rounded-xl border border-border bg-card" open={hasSelection}>
      <summary className="flex cursor-pointer list-none items-center justify-between gap-2 px-(--density-inset) py-(--density-gap) text-sm font-medium [&::-webkit-details-marker]:hidden">
        <span className="inline-flex items-center gap-2">
          <SlidersHorizontalIcon aria-hidden="true" className="size-4 text-muted-foreground" />
          {hasSelection
            ? t("stories.filters.categoryFilterActive", { count: selected.length })
            : t("stories.filters.categoryFilter")}
        </span>
        <ChevronDownIcon
          aria-hidden="true"
          className="size-4 text-muted-foreground transition-transform group-open:rotate-180"
        />
      </summary>

      <form
        method="get"
        action="/stories"
        className="flex flex-col gap-3 border-t border-border px-(--density-inset) py-(--density-gap)"
      >
        {q ? <input type="hidden" name="q" value={q} /> : null}
        {sort && sort !== "newest" ? <input type="hidden" name="sort" value={sort} /> : null}

        <CategoryPicker
          categories={categories.map((category) => ({ id: category.id, name: category.name }))}
          selected={selected}
          name="category"
          idPrefix="stories-category"
          showLabel
          hint={t("stories.filters.categoryLimit")}
        />

        <div className="flex flex-wrap items-center gap-2">
          <Button type="submit" size="sm">
            {t("stories.filters.applyFilters")}
          </Button>
          {hasSelection ? (
            <Link
              href={clearLink}
              className="text-xs text-muted-foreground underline underline-offset-4 hover:text-foreground"
            >
              {t("stories.filters.clearFilters")}
            </Link>
          ) : null}
        </div>
      </form>
    </details>
  );
}
