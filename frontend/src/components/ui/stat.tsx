import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

type StatProps = {
  label: string;
  value: ReactNode;
  hint?: string;
  icon?: ReactNode;
};

/** Headline metric tile. Use inside `StatGrid`. */
export function Stat({ label, value, hint, icon }: StatProps) {
  return (
    <div className="flex min-w-0 flex-col gap-1 rounded-xl border border-border bg-card p-(--density-inset)">
      <dt className="flex items-center gap-1.5 text-xs text-muted-foreground">
        {icon}
        {label}
      </dt>
      <dd className="font-heading text-xl font-medium tracking-tight tabular-nums">{value}</dd>
      {hint ? <p className="text-xs text-muted-foreground">{hint}</p> : null}
    </div>
  );
}

type StatGridProps = {
  items: StatProps[];
  columns?: 2 | 3 | 4;
  className?: string;
};

export function StatGrid({ items, columns = 4, className }: StatGridProps) {
  return (
    <dl
      className={cn(
        "grid grid-cols-2 gap-(--density-gap)",
        columns === 2 ? "sm:grid-cols-2" : columns === 3 ? "sm:grid-cols-3" : "sm:grid-cols-4",
        className,
      )}
    >
      {items.map((item) => (
        <Stat key={item.label} {...item} />
      ))}
    </dl>
  );
}
