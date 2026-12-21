import { Skeleton } from "@/components/ui/skeleton";

/**
 * Full-page placeholder for routes without a shared layout. The width matches `MoneyShell`
 * (`max-w-4xl`), its only caller today, so the skeleton does not resize when the page arrives.
 */
export function PageSkeleton({ rows = 3 }: { rows?: number }) {
  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6">
      <div className="flex flex-col gap-2">
        <Skeleton className="h-8 w-52" />
        <Skeleton className="h-4 w-full max-w-xl" />
      </div>
      <div className="flex flex-col gap-(--density-gap)">
        {Array.from({ length: rows }, (_, index) => (
          <Skeleton key={index} className="h-24 w-full rounded-xl" />
        ))}
      </div>
    </div>
  );
}

/** Content placeholder rendered inside an area layout that already has the page shell. */
export function PanelSkeleton({ rows = 3 }: { rows?: number }) {
  return (
    <div className="flex flex-col gap-(--density-section)">
      <div className="flex flex-col gap-2">
        <Skeleton className="h-8 w-52" />
        <Skeleton className="h-4 w-full max-w-xl" />
      </div>
      <div className="flex flex-col gap-(--density-gap)">
        {Array.from({ length: rows }, (_, index) => (
          <Skeleton key={index} className="h-24 w-full rounded-xl" />
        ))}
      </div>
    </div>
  );
}
