"use client";

import type { SortingState, Updater } from "@tanstack/react-table";
import { usePathname, useRouter, useSearchParams } from "next/navigation";
import { useCallback, useMemo } from "react";

/**
 * URL-driven server-side sorting for admin tables (F-23).
 *
 * The tables used to sort only the page of rows the server had already fetched. Now a column
 * click writes `?sort=&order=` to the URL, the Server Component refetches with those parameters,
 * and the SQL does the ordering. Falls back to `defaultSorting` when the URL carries no choice.
 */
export function useAdminSorting(defaultSorting: SortingState) {
  const router = useRouter();
  const pathname = usePathname();
  const searchParams = useSearchParams();

  const sorting = useMemo<SortingState>(() => {
    const sort = searchParams.get("sort");
    if (!sort) return defaultSorting;
    return [{ id: sort, desc: searchParams.get("order") !== "asc" }];
  }, [searchParams, defaultSorting]);

  const onSortingChange = useCallback(
    (updater: Updater<SortingState>) => {
      const next = typeof updater === "function" ? updater(sorting) : updater;
      const params = new URLSearchParams(searchParams.toString());
      const first = next[0];
      if (first) {
        params.set("sort", first.id);
        params.set("order", first.desc ? "desc" : "asc");
      } else {
        params.delete("sort");
        params.delete("order");
      }
      router.replace(`${pathname}?${params.toString()}`, { scroll: false });
    },
    [router, pathname, searchParams, sorting],
  );

  return { sorting, onSortingChange };
}
