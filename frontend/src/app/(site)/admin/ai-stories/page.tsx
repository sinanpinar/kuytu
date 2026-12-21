import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { AiGenerationAdmin } from "@/components/admin/ai-generation-admin";
import { getAdminAiJobs, getAdminAiPrices, getAdminAiSettings } from "@/lib/api/ai-generation";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("aiStory.adminTitle"),
    t("aiStory.adminDescription"),
    "/admin/ai-stories",
  );
}

export default async function AdminAiStoriesPage() {
  const token = await readAccessToken();
  if (!token) notFound();

  const [prices, settings, jobs] = await Promise.all([
    getAdminAiPrices(token),
    getAdminAiSettings(token),
    getAdminAiJobs(token),
  ]);
  if (!settings) notFound();

  return (
    <div className="flex flex-col gap-(--density-section)">
      <header className="flex flex-col gap-1">
        <h2 className="font-heading text-xl font-semibold tracking-tight">
          {t("aiStory.adminTitle")}
        </h2>
        <p className="text-sm text-muted-foreground">{t("aiStory.adminDescription")}</p>
      </header>
      <AiGenerationAdmin initialPrices={prices} initialSettings={settings} initialJobs={jobs} />
    </div>
  );
}
