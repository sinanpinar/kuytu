import type { Metadata } from "next";
import Link from "next/link";

import { CopyrightForm } from "@/components/reports/copyright-form";
import { t } from "@/lib/i18n";
import { LEGAL_DOCUMENTS } from "@/lib/legal/config";
import { pageMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return pageMetadata({
    title: t("reports.copyrightTitle"),
    description: t("reports.copyrightDescription"),
    path: "/copyright",
    type: "article",
    publishedTime: LEGAL_DOCUMENTS.effective,
    modifiedTime: LEGAL_DOCUMENTS.updated,
  });
}

type Props = { searchParams: Promise<{ story?: string }> };

function firstNumber(raw: string | undefined): number | undefined {
  const value = Number.parseInt(raw ?? "", 10);
  return Number.isFinite(value) && value > 0 ? value : undefined;
}

/**
 * The copyright complaint form.
 *
 * No session is required (F-96): a rightsholder who has never signed up must be able to send a
 * takedown notice, and the notice carries their own name, address and signature. The page's
 * policy link explains what a complete notice contains and how a counter-notice works.
 */
export default async function CopyrightPage({ searchParams }: Props) {
  const { story } = await searchParams;

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6">
      <header className="flex flex-col gap-2">
        <h1 className="font-heading text-2xl font-semibold tracking-tight">
          {t("reports.copyrightTitle")}
        </h1>
        <p className="max-w-prose text-sm text-muted-foreground">
          {t("reports.copyrightDescription")}
        </p>
        <p className="max-w-prose text-sm text-muted-foreground">
          <Link href="/dmca" className="text-primary underline underline-offset-4">
            {t("legal.pages.dmca.label")}
          </Link>
          {" — "}
          {t("legal.copyrightPolicyHint")}
        </p>
      </header>

      <CopyrightForm defaultTargetId={firstNumber(story)} />
    </div>
  );
}
