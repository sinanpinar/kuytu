"use client";

import { useState } from "react";

import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { t } from "@/lib/i18n";
import { MAX_FILTER_CATEGORIES } from "@/lib/search-params";
import { cn } from "@/lib/utils";

type Props = {
  categories: Array<{ id: number; name: string }>;
  /** Ids that start checked. */
  selected: number[];
  /**
   * Field name submitted with a plain GET form. Two checked boxes produce
   * `?category=1&category=2`, which the backend combines with AND.
   */
  name?: string;
  disabled?: boolean;
  /** Present when a client form (react-hook-form) owns the value. */
  onChange?: (ids: number[]) => void;
  idPrefix?: string;
  /** Optional legend renderer; the discovery pages supply their own `<legend>`. */
  showLabel?: boolean;
  /** Overrides the counter hint; studio forms describe what the choice does instead of filtering. */
  hint?: string;
  /** Scroll-box classes, for callers that share a row height with a sibling picker. */
  className?: string;
};

/**
 * Category checkboxes with the “at most three” rule enforced in the browser. The backend repeats
 * the same rule, so disabling the fourth box is a convenience, not the security boundary.
 */
export function CategoryPicker({
  categories,
  selected,
  name,
  disabled = false,
  onChange,
  idPrefix = "category",
  showLabel = false,
  hint,
  className,
}: Props) {
  const [internal, setInternal] = useState<number[]>(selected);
  // Controlled when a parent owns the value (`onChange`), so an external reset — a "new story"
  // page restored from the router cache — is reflected here; the free-form GET use keeps its own
  // state and relies on the native inputs.
  const checked = onChange ? selected : internal;
  const atLimit = checked.length >= MAX_FILTER_CATEGORIES;

  function toggle(categoryId: number, isChecked: boolean) {
    const next = isChecked
      ? [...checked, categoryId].slice(0, MAX_FILTER_CATEGORIES)
      : checked.filter((id) => id !== categoryId);
    setInternal(next);
    onChange?.(next);
  }

  return (
    <div className="flex flex-col gap-2">
      {showLabel ? (
        <Label className="text-xs font-medium text-muted-foreground">
          {t("stories.filters.categories")}
        </Label>
      ) : null}

      <div
        className={cn(
          "grid max-h-60 gap-2 overflow-y-auto rounded-md border border-input p-2 sm:grid-cols-2 lg:grid-cols-3",
          className,
        )}
      >
        {categories.map((category) => {
          const isChecked = checked.includes(category.id);
          const isBlocked = disabled || (atLimit && !isChecked);
          const labelId = `${idPrefix}-${category.id}-label`;
          return (
            // A row-level click toggles the box: Base UI renders the checkbox as a
            // `span[role=checkbox]` and keeps the `id` on the hidden form input, so a `htmlFor`
            // label never activates it. Clicks that land on the checkbox itself are ignored here
            // to avoid a double toggle.
            <div
              key={category.id}
              onClick={(event) => {
                if ((event.target as HTMLElement).closest('[role="checkbox"]')) return;
                if (!isBlocked) toggle(category.id, !isChecked);
              }}
              className={cn(
                "flex h-full min-w-0 items-center gap-2 rounded-sm px-1 text-sm transition-colors",
                isBlocked ? "cursor-not-allowed opacity-60" : "cursor-pointer hover:bg-muted/60",
              )}
            >
              <Checkbox
                id={`${idPrefix}-${category.id}`}
                name={name}
                value={String(category.id)}
                aria-labelledby={labelId}
                checked={isChecked}
                disabled={isBlocked}
                onCheckedChange={(value) => toggle(category.id, value === true)}
              />
              <span id={labelId} className="truncate" title={category.name}>
                {category.name}
              </span>
            </div>
          );
        })}
      </div>

      <p className="text-xs text-muted-foreground">
        {checked.length}/{MAX_FILTER_CATEGORIES}
        {hint ? ` · ${hint}` : ` · ${t("stories.filters.categoryLimit")}`}
      </p>
    </div>
  );
}
