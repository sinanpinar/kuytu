import type { ReactNode } from "react";

import { Breadcrumbs, type Crumb } from "@/components/ui/breadcrumbs";

type Props = {
  /** The trail back to the queue or the inbox. The last entry is the current case. */
  breadcrumb: Crumb[];
  /** Small label above the title, e.g. "Story" or "Content report". */
  eyebrow?: string;
  title: string;
  description?: string | null;
  /** Status badges: lifecycle, priority, AI state, claim. */
  badges?: ReactNode;
  /** Quiet fact line under the badges: revision, author, submitted date. */
  meta?: ReactNode;
};

/**
 * Shared head of a moderation case page: breadcrumb, title, explanation, the status badges and the
 * quiet fact line. The three case pages (story, chapter, report) used to repeat this block by hand
 * and print raw enums; one component keeps the order and the typography the same everywhere
 * (ADR-141).
 */
export function CaseHeader({ breadcrumb, eyebrow, title, description, badges, meta }: Props) {
  return (
    <header className="flex flex-col gap-(--density-gap)">
      <Breadcrumbs items={breadcrumb} />

      <div className="flex flex-col gap-1.5">
        {eyebrow ? (
          <span className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
            {eyebrow}
          </span>
        ) : null}
        <h2 className="font-heading text-xl font-semibold tracking-tight text-balance break-words sm:text-2xl">
          {title}
        </h2>
        {description ? (
          <p className="max-w-3xl text-sm leading-relaxed text-muted-foreground">{description}</p>
        ) : null}
      </div>

      {badges ? <div className="flex flex-wrap items-center gap-2">{badges}</div> : null}

      {meta ? (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
          {meta}
        </div>
      ) : null}
    </header>
  );
}
