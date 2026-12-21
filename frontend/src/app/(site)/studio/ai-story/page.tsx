import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { PageHeader } from "@/components/ui/page-header";
import { AiStoryForm } from "@/components/studio/ai-story-form";
import { getAiStoryConfig, getAiStoryJobs } from "@/lib/api/ai-generation";
import { getCategories, getTags } from "@/lib/api/catalog";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("aiStory.title"), t("aiStory.description"), "/studio/ai-story");
}

export default async function AiStoryPage() {
  await requireUser("/studio/ai-story");
  const token = await readAccessToken();
  if (!token) notFound();

  const [config, jobs, categories, tags] = await Promise.all([
    getAiStoryConfig(token),
    getAiStoryJobs(token),
    getCategories(),
    getTags(),
  ]);
  if (!config) notFound();

  return (
    <div className="flex w-full flex-col gap-(--density-section)">
      <PageHeader title={t("aiStory.title")} description={t("aiStory.description")} />
      <AiStoryForm
        config={config}
        categories={categories.filter((category) => category.is_active)}
        tags={tags.filter((tag) => tag.is_active)}
        initialJobs={jobs}
      />
    </div>
  );
}
