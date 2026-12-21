import { StoryGridSkeleton } from "@/components/story/story-grid";
import { Skeleton } from "@/components/ui/skeleton";

/** Route-level loading skeleton: mirrors the search card, the toolbar and the grid. */
export default function StoriesLoading() {
  return (
    <div className="mx-auto flex w-full max-w-7xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6 lg:px-8">
      <div className="flex flex-col gap-2">
        <Skeleton className="h-7 w-56" />
        <Skeleton className="h-4 w-full max-w-xl" />
      </div>

      <div className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)">
        <Skeleton className="h-11 w-full" />
        <Skeleton className="h-3 w-72" />
      </div>

      <div className="flex items-end justify-between gap-3">
        <Skeleton className="h-6 w-32" />
        <Skeleton className="h-9 w-40" />
      </div>

      <StoryGridSkeleton />
    </div>
  );
}
