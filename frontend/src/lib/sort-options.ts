import { t } from "@/lib/i18n";
import type { SortOrder } from "@/lib/search-params";

/**
 * The catalogue's order options, in the order the chips show them.
 *
 * One list for every discovery surface (`/stories`, `/category`, `/tag`): a new order is added
 * here and the API whitelist (`repo::story::StoryFilters::order`) and the type of `StoriesQuery`
 * are the other two places that must agree.
 */
export const SORT_OPTIONS: ReadonlyArray<{ value: SortOrder; label: string }> = [
  { value: "newest", label: t("stories.filters.sortNewest") },
  { value: "most_read", label: t("stories.filters.sortMostRead") },
  { value: "most_liked", label: t("stories.filters.sortMostLiked") },
  { value: "popular", label: t("stories.filters.sortPopular") },
  { value: "oldest", label: t("stories.filters.sortOldest") },
];

/** The label of one order, for pills and headings. */
export function sortLabel(value: SortOrder): string {
  return SORT_OPTIONS.find((option) => option.value === value)?.label ?? value;
}
