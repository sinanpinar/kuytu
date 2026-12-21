import { StoryGridSkeleton } from "@/components/story/story-grid";
import { Skeleton } from "@/components/ui/skeleton";

/** Shared loading shape for the category, tag and author feeds. */
export default function ListingLoading() {
  return (
    <div className="mx-auto flex w-full max-w-7xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6 lg:px-8">
      <div className="flex flex-col gap-2">
        <Skeleton className="h-7 w-48" />
        <Skeleton className="h-4 w-full max-w-xl" />
      </div>
      <StoryGridSkeleton />
    </div>
  );
}
