import Link from "next/link";
import type { ReactNode } from "react";

export type AccountStat = {
  /** Where the tile leads; the whole tile is one link. */
  href: string;
  label: string;
  value: ReactNode;
  /** A quiet second line under the number. */
  hint?: string;
};

/**
 * Linked headline tiles for the account overview.
 *
 * The whole tile is the link (the same pattern the order list uses), so the card never carries a
 * second control next to its number. A `<ul>` rather than a `<dl>`: an anchor is not a valid
 * child of a description list.
 */
export function AccountStats({ items, label }: { items: AccountStat[]; label: string }) {
  return (
    <ul aria-label={label} className="grid grid-cols-2 gap-(--density-gap) sm:grid-cols-4">
      {items.map((item) => (
        <li key={item.label} className="min-w-0">
          <Link
            href={item.href}
            className="flex h-full min-w-0 flex-col gap-1 rounded-xl border border-border bg-card p-(--density-inset) transition-colors outline-none hover:border-primary/50 hover:bg-muted/40 focus-visible:ring-3 focus-visible:ring-ring/50"
          >
            <span className="text-xs text-muted-foreground">{item.label}</span>
            <span className="font-heading text-xl font-medium tracking-tight break-words tabular-nums">
              {item.value}
            </span>
            {item.hint ? (
              <span className="truncate text-xs text-muted-foreground">{item.hint}</span>
            ) : null}
          </Link>
        </li>
      ))}
    </ul>
  );
}
