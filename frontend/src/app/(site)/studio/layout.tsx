import type { ReactNode } from "react";

import { StudioNav } from "@/components/studio/studio-nav";
import { requireUser } from "@/lib/auth/require-user";

/** One guard, one width and one sub-navigation for the author studio. */
export default async function StudioLayout({ children }: { children: ReactNode }) {
  await requireUser("/studio");

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6">
      <StudioNav />
      {children}
    </div>
  );
}
