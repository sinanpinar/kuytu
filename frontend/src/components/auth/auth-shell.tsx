import Link from "next/link";
import type { ReactNode } from "react";

import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { t } from "@/lib/i18n";

/**
 * One layout for every auth screen: the brand, the title, the explanation and one surface.
 *
 * These pages carry no header or footer (ADR-024): the reader is in the middle of a single task —
 * typing a code — and the site chrome only competes with it. A brand link is the one way back, and
 * the `<main>` landmark keeps the page valid and screen-reader friendly even without `(site)`.
 */
export function AuthShell({
  title,
  description,
  children,
  footer,
}: {
  title: string;
  description: string;
  children: ReactNode;
  footer?: ReactNode;
}) {
  return (
    <main
      id="main-content"
      className="mx-auto flex min-h-dvh w-full max-w-md flex-col justify-center gap-(--density-section) px-4 py-10 sm:px-6"
    >
      <Link
        href="/"
        className="flex w-fit items-center gap-(--density-gap) font-heading text-sm font-semibold tracking-tight text-muted-foreground transition-colors hover:text-foreground"
      >
        <span
          aria-hidden="true"
          className="grid size-7 place-items-center rounded-full bg-primary text-[11px] font-bold text-primary-foreground"
        >
          K
        </span>
        <span>{t("app.name")}</span>
        <span className="sr-only">{t("shell.brandHome")}</span>
      </Link>

      <div className="flex flex-col gap-(--density-stack)">
        <PageHeader title={title} description={description} />
        <SectionCard>{children}</SectionCard>
        {footer ? <div className="text-xs text-muted-foreground">{footer}</div> : null}
      </div>
    </main>
  );
}
