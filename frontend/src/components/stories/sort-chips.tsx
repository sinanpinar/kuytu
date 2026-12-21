import Link from "next/link";

import { t } from "@/lib/i18n";
import { storiesHref, type SortOrder } from "@/lib/search-params";
import { SORT_OPTIONS } from "@/lib/sort-options";
import { cn } from "@/lib/utils";

type Props = {
  basePath: string;
  value: SortOrder;
  /** Kept across a sort change, so ordering never costs the reader their search or filter. */
  q?: string;
  categories?: number[];
};

/**
 * The order control: plain links, so it works without JavaScript, stays shareable and the back
 * button steps through orders. Changing the order drops `skip` (a new order starts at page one)
 * and keeps the search and category filter.
 *
 * The group is labelled `Order` (`stories.filters.sort`), which is the control's accessible name.
 */
export function SortChips({ basePath, value, q, categories }: Props) {
  return (
    <nav aria-label={t("stories.filters.sort")} className="flex flex-col gap-1.5">
      <span className="text-xs font-medium text-muted-foreground">{t("stories.filters.sort")}</span>
      <ul className="flex flex-wrap items-center gap-1.5">
        {SORT_OPTIONS.map((option) => {
          const active = option.value === value;
          return (
            <li key={option.value}>
              <Link
                href={storiesHref(basePath, { q, sort: option.value, categories })}
                aria-current={active ? "page" : undefined}
                scroll={false}
                className={cn(
                  "inline-flex h-8 items-center rounded-full border px-3 text-xs font-medium transition-colors",
                  active
                    ? "border-primary bg-primary text-primary-foreground"
                    : "border-border bg-background text-muted-foreground hover:bg-muted hover:text-foreground",
                )}
              >
                {option.label}
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
