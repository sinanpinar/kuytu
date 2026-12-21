import { Fragment, type ReactNode } from "react";

import { StoryCard } from "@/components/story/story-card";
import { Skeleton } from "@/components/ui/skeleton";
import type { StoryListItem } from "@/lib/api/catalog";

type ListProps = {
  stories: StoryListItem[];
  label: string;
  /**
   * An in-feed unit rendered as a full-width row after `after` cards.
   *
   * A grid cell rather than a floating box: `col-span-full` keeps the unit inside the grid's own
   * rhythm, so it aligns with the cards instead of breaking the column count (ADR-133). The caller
   * passes the node only when the placement is enabled, so a parked in-feed slot leaves no empty row.
   */
  infeed?: { after: number; node: ReactNode };
  /** Show a 1–3 rank badge on the first three cards (the home order rails). */
  ranked?: boolean;
};

/** Responsive story grid; the caller owns empty/error states. */
export function StoryGrid({ stories, label, infeed, ranked = false }: ListProps) {
  return (
    <ul aria-label={label} className="grid gap-(--density-gap) sm:grid-cols-2 lg:grid-cols-3">
      {stories.map((story, index) => (
        <Fragment key={story.id}>
          <li className="min-w-0">
            <StoryCard story={story} rank={ranked && index < 3 ? index + 1 : undefined} />
          </li>
          {infeed && index + 1 === infeed.after ? (
            <li className="col-span-full min-w-0">{infeed.node}</li>
          ) : null}
        </Fragment>
      ))}
    </ul>
  );
}

/** Loading placeholder that matches the card shape, so the layout does not jump. */
export function StoryGridSkeleton({ count = 6 }: { count?: number }) {
  return (
    <div aria-hidden="true" className="grid gap-(--density-gap) sm:grid-cols-2 lg:grid-cols-3">
      {Array.from({ length: count }, (_, index) => (
        <div key={index} className="flex flex-col gap-3 rounded-xl border border-border p-4">
          <Skeleton className="h-5 w-16" />
          <Skeleton className="h-5 w-3/4" />
          <Skeleton className="h-4 w-full" />
          <Skeleton className="h-4 w-2/3" />
          <Skeleton className="mt-2 h-3 w-1/3" />
        </div>
      ))}
    </div>
  );
}
