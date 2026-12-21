import type { Metadata } from "next";

import { StoryForm } from "@/components/studio/story-form";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { getCategories, getTags } from "@/lib/api/catalog";
import { requireUser } from "@/lib/auth/require-user";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("studio.newStory"), t("studio.description"), "/studio/story/new");
}

export default async function NewStoryPage() {
  await requireUser("/studio/story/new");
  const [categories, tags] = await Promise.all([getCategories(), getTags()]);

  return (
    <div className="flex w-full flex-col gap-(--density-section)">
      <PageHeader
        title={t("studio.newStory")}
        description={t("studio.description")}
        breadcrumb={[
          { label: t("studio.title"), href: "/studio" },
          { label: t("studio.newStory") },
        ]}
      />

      <SectionCard>
        <StoryForm
          categories={categories.filter((category) => category.is_active)}
          tags={tags.filter((tag) => tag.is_active)}
        />
      </SectionCard>
    </div>
  );
}
