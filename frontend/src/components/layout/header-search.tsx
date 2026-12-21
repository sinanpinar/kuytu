"use client";

import { SearchIcon } from "lucide-react";
import { usePathname } from "next/navigation";

import { t } from "@/lib/i18n";

/**
 * The quick search box in the header (desktop only).
 *
 * Hidden on `/stories`, which owns the full search form: the header's copy would put a second
 * `searchbox` on the same page — two controls for one query — and the browser suite addresses the
 * discovery page's box by role. A plain GET form, so it works without JavaScript.
 */
export function HeaderSearch() {
  const pathname = usePathname();
  if (pathname === "/stories" || pathname.startsWith("/stories/")) return null;

  return (
    <form method="get" action="/stories" role="search" className="hidden w-56 items-center md:flex">
      <label htmlFor="header-q" className="sr-only">
        {t("stories.search.label")}
      </label>
      <div className="relative w-full">
        <SearchIcon
          aria-hidden="true"
          className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
        />
        <input
          id="header-q"
          type="search"
          name="q"
          placeholder={t("stories.search.placeholder")}
          autoComplete="off"
          maxLength={200}
          className="h-9 w-full rounded-full border border-input bg-transparent pr-3 pl-8 text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50"
        />
      </div>
    </form>
  );
}
