import type { ReactNode } from "react";

import { MoneyNav } from "@/components/money/money-nav";

/**
 * Shared width and sub-navigation for every money page: wallet, buy coins, orders, order detail,
 * subscription and the checkout result. One container means the tabs stay put while the reader
 * moves between them — the pages used to mix `max-w-3xl` and `max-w-5xl` and the navigation
 * jumped on every click (ADR-139). The loading skeleton in `feedback/skeletons.tsx` uses the
 * same width, so the placeholder does not resize either.
 */
export function MoneyShell({ children }: { children: ReactNode }) {
  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6">
      <MoneyNav />
      {children}
    </div>
  );
}
