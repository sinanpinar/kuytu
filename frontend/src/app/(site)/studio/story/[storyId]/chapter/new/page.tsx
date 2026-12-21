import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { ChapterForm } from "@/components/studio/chapter-form";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { getStudioStory } from "@/lib/api/studio";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

type Props = { params: Promise<{ storyId: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("studio.chapterNewTitle"), t("studio.description"), "/studio");
}

function parseId(raw: string): number | null {
  const value = Number.parseInt(raw, 10);
  return Number.isFinite(value) && value > 0 ? value : null;
}

export default async function NewChapterPage({ params }: Props) {
  const { storyId } = await params;
  const id = parseId(storyId);
  if (!id) notFound();

  const user = await requireUser(`/studio/story/${id}/chapter/new`);
  const token = await readAccessToken();
  if (!token) notFound();

  const story = await getStudioStory(token, id);
  if (!story || story.author_id !== user.id) notFound();

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-(--density-section)">
      <PageHeader
        title={t("studio.chapterNewTitle")}
        description={story.title}
        breadcrumb={[
          { label: t("studio.title"), href: "/studio" },
          { label: story.title, href: `/studio/story/${story.id}` },
          { label: t("studio.chapterNewTitle") },
        ]}
      />

      <SectionCard>
        <ChapterForm storyId={story.id} />
      </SectionCard>
    </div>
  );
}
