import Link from "next/link";

import { ChevronRightIcon } from "lucide-react";

import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

export type Crumb = { label: string; href?: string };

/** Trail for nested pages. The last item is the current page and is not a link. */
export function Breadcrumbs({ items, className }: { items: Crumb[]; className?: string }) {
  if (items.length === 0) return null;

  return (
    <nav aria-label={t("shell.breadcrumb")} className={cn("text-xs", className)}>
      <ol className="flex min-w-0 flex-wrap items-center gap-1.5">
        {items.map((item, index) => {
          const current = index === items.length - 1;
          return (
            <li key={`${item.label}-${index}`} className="flex min-w-0 items-center gap-1.5">
              {item.href && !current ? (
                <Link
                  href={item.href}
                  className="text-muted-foreground transition-colors hover:text-foreground"
                >
                  {item.label}
                </Link>
              ) : (
                <span
                  aria-current={current ? "page" : undefined}
                  className={cn("max-w-64 truncate", current ? "text-foreground" : "text-muted-foreground")}
                >
                  {item.label}
                </span>
              )}
              {current ? null : (
                <ChevronRightIcon aria-hidden="true" className="size-3 text-muted-foreground" />
              )}
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
