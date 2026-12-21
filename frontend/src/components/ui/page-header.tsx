import type { ReactNode } from "react";

import { Breadcrumbs, type Crumb } from "@/components/ui/breadcrumbs";
import { cn } from "@/lib/utils";

type Props = {
  title: string;
  description?: string;
  /** Primary and secondary actions, right-aligned from `sm` up. */
  actions?: ReactNode;
  breadcrumb?: Crumb[];
  /** Small label above the title, e.g. a section name. */
  eyebrow?: string;
  className?: string;
};

/** The one page heading pattern: optional trail, title, explanation and the action bar. */
export function PageHeader({
  title,
  description,
  actions,
  breadcrumb,
  eyebrow,
  className,
}: Props) {
  return (
    <header className={cn("flex flex-col gap-(--density-gap)", className)}>
      {breadcrumb && breadcrumb.length > 0 ? <Breadcrumbs items={breadcrumb} /> : null}

      <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-3">
        <div className="flex min-w-0 flex-col gap-1.5">
          {eyebrow ? (
            <span className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
              {eyebrow}
            </span>
          ) : null}
          <h1 className="font-heading text-2xl font-semibold tracking-tight text-balance break-words">
            {title}
          </h1>
          {description ? (
            <p className="max-w-2xl text-sm leading-relaxed text-muted-foreground">{description}</p>
          ) : null}
        </div>

        {actions ? <div className="flex flex-wrap items-center gap-2">{actions}</div> : null}
      </div>
    </header>
  );
}
