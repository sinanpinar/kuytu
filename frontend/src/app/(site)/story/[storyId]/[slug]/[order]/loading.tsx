import { Skeleton } from "@/components/ui/skeleton";

/** Reading layout skeleton: header, measure-width lines and the comment placeholder. */
export default function ReaderLoading() {
  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-6 px-4 py-10 sm:px-6">
      <Skeleton className="h-3 w-40" />
      <div className="flex flex-col gap-2">
        <Skeleton className="h-8 w-2/3" />
        <Skeleton className="h-3 w-32" />
      </div>
      <div className="mx-auto flex w-full max-w-[68ch] flex-col gap-3">
        {Array.from({ length: 8 }, (_, index) => (
          <Skeleton key={index} className="h-4 w-full" />
        ))}
      </div>
    </div>
  );
}
