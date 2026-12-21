import Link from "next/link";

import { buttonVariants } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Props = {
  basePath: string;
  /** Current filters, preserved on both links (a filter may repeat, e.g. `category`). */
  query: Record<string, string | string[] | undefined>;
  skip: number;
  limit: number;
  hasNext: boolean;
  /** Optional exact total; when present the pager renders numbered pages. */
  total?: number;
  /**
   * The query parameter that carries `skip` (default `"skip"`).
   *
   * A page with two independent lists — the author page's shelf and its followers — needs its own
   * offset per list, otherwise paging one silently pages the other (ADR-137).
   */
  skipParam?: string;
};

function href(
  basePath: string,
  query: Props["query"],
  skip: number,
  limit: number,
  skipParam: string,
): string {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (Array.isArray(value)) {
      for (const item of value) {
        if (item) params.append(key, item);
      }
    } else if (value) {
      params.set(key, value);
    }
  }
  params.set(skipParam, String(skip));
  params.set("limit", String(limit));
  return `${basePath}?${params.toString()}`;
}

/**
 * Offset pager. With a total it renders numbered pages; without one it falls back to
 * previous/next only (the older list endpoints do not return a count).
 */
export function Pager({ basePath, query, skip, limit, hasNext, total, skipParam = "skip" }: Props) {
  const previousSkip = Math.max(0, skip - limit);
  const current = Math.floor(skip / limit) + 1;
  const pageCount = total === undefined ? null : Math.max(1, Math.ceil(total / limit));
  const canGoNext = pageCount === null ? hasNext : current < pageCount;

  return (
    <nav
      className="flex flex-wrap items-center justify-between gap-2"
      aria-label={t("pagination.label")}
    >
      <PageLink
        basePath={basePath}
        query={query}
        skip={previousSkip}
        limit={limit}
        skipParam={skipParam}
        enabled={skip > 0}
        rel="prev"
      >
        ← {t("pagination.previous")}
      </PageLink>

      <div className="flex flex-wrap items-center gap-1">
        {pageCount !== null && pageCount <= 7 ? (
          Array.from({ length: pageCount }, (_, index) => index + 1).map((page) => (
            <Link
              key={page}
              href={href(basePath, query, (page - 1) * limit, limit, skipParam)}
              aria-current={page === current ? "page" : undefined}
              className={cn(
                "inline-flex size-8 items-center justify-center rounded-lg border text-xs tabular-nums transition-colors",
                page === current
                  ? "border-primary bg-primary text-primary-foreground"
                  : "border-border text-muted-foreground hover:bg-muted hover:text-foreground",
              )}
            >
              {page}
            </Link>
          ))
        ) : (
          <span className="text-xs text-muted-foreground">
            {t("pagination.label")} {current}
            {pageCount !== null ? ` ${t("pagination.of")} ${pageCount}` : ""}
          </span>
        )}
      </div>

      <PageLink
        basePath={basePath}
        query={query}
        skip={skip + limit}
        limit={limit}
        skipParam={skipParam}
        enabled={canGoNext}
        rel="next"
      >
        {t("pagination.next")} →
      </PageLink>
    </nav>
  );
}

function PageLink({
  basePath,
  query,
  skip,
  limit,
  skipParam,
  enabled,
  rel,
  children,
}: {
  basePath: string;
  query: Props["query"];
  skip: number;
  limit: number;
  skipParam: string;
  enabled: boolean;
  rel: "prev" | "next";
  children: React.ReactNode;
}) {
  if (!enabled) {
    return (
      <span
        aria-disabled="true"
        className={cn(
          buttonVariants({ variant: "outline", size: "sm" }),
          "pointer-events-none opacity-40",
        )}
      >
        {children}
      </span>
    );
  }

  return (
    <Link
      href={href(basePath, query, skip, limit, skipParam)}
      rel={rel}
      className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
    >
      {children}
    </Link>
  );
}
