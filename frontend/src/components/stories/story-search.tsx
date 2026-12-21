import { SearchIcon } from "lucide-react";
import Link from "next/link";

import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { storiesHref, type SortOrder } from "@/lib/search-params";

type Props = {
  /** Current search value, echoed back into the field. */
  query?: string;
  /** Kept on the query string so ordering survives a new search (`"newest"` is the default). */
  sort?: string;
  /** Kept on the query string so the category filter survives a new search. */
  categories?: number[];
};

/**
 * The one discovery control: a plain GET form, so it works without JavaScript, keeps the URL as
 * the single source of truth and stays shareable. Every word typed has to match a title, a
 * description, a category or a tag (the backend AND rule).
 */
export function StorySearch({ query, sort, categories }: Props) {
  return (
    <form method="get" action="/stories" role="search" className="flex flex-col gap-2">
      {sort && sort !== "newest" ? <input type="hidden" name="sort" value={sort} /> : null}
      {(categories ?? []).map((id) => (
        <input key={id} type="hidden" name="category" value={String(id)} />
      ))}

      <div className="flex flex-col gap-2 sm:flex-row">
        <div className="relative flex-1">
          <label htmlFor="stories-q" className="sr-only">
            {t("stories.search.label")}
          </label>
          <SearchIcon
            aria-hidden="true"
            className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
          />
          <input
            id="stories-q"
            type="search"
            name="q"
            defaultValue={query ?? ""}
            placeholder={t("stories.search.placeholder")}
            autoComplete="off"
            maxLength={200}
            className="h-11 w-full rounded-lg border border-input bg-transparent pr-3 pl-9 text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50"
          />
        </div>

        <div className="flex items-center gap-2">
          <Button type="submit" className="h-11 px-5">
            {t("stories.search.submit")}
          </Button>
          {query ? (
            <Link
              href={storiesHref("/stories", {
                sort: sort === "newest" ? undefined : (sort as SortOrder | undefined),
                categories,
              })}
              className="text-xs text-muted-foreground underline underline-offset-4 hover:text-foreground"
            >
              {t("stories.search.clear")}
            </Link>
          ) : null}
        </div>
      </div>

      <p className="text-xs text-muted-foreground">{t("stories.search.hint")}</p>
    </form>
  );
}
