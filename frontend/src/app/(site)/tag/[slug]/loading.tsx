import { StoryGridSkeleton } from "@/components/story/story-grid";
import { Skeleton } from "@/components/ui/skeleton";

/** Loading shape for a tag feed. */
export default function TagLoading() {
  return (
    <div className="mx-auto flex w-full max-w-7xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6 lg:px-8">
      <Skeleton className="h-7 w-56" />
      <StoryGridSkeleton />
    </div>
  );
}
