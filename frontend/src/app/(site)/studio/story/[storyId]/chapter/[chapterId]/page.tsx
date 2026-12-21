import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { ChapterForm } from "@/components/studio/chapter-form";
import { SubmitChapterButton } from "@/components/studio/submit-chapter-button";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { getAutosaveDraft, getStudioChapter, getStudioStory } from "@/lib/api/studio";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

type Props = { params: Promise<{ storyId: string; chapterId: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("studio.chapterEditTitle"), t("studio.description"), "/studio");
}

function parseId(raw: string): number | null {
  const value = Number.parseInt(raw, 10);
  return Number.isFinite(value) && value > 0 ? value : null;
}

export default async function ChapterEditorPage({ params }: Props) {
  const { storyId, chapterId } = await params;
  const story = parseId(storyId);
  const chapter = parseId(chapterId);
  if (!story || !chapter) notFound();

  const user = await requireUser(`/studio/story/${story}/chapter/${chapter}`);
  const token = await readAccessToken();
  if (!token) notFound();

  const storyRecord = await getStudioStory(token, story);
  if (!storyRecord || storyRecord.author_id !== user.id) notFound();

  const [chapterRecord, autosave] = await Promise.all([
    getStudioChapter(token, story, chapter),
    getAutosaveDraft(token, story, chapter),
  ]);

  if (!chapterRecord || chapterRecord.story_id !== storyRecord.id) notFound();

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-(--density-section)">
      <PageHeader
        title={t("studio.chapterEditTitle")}
        description={storyRecord.title}
        breadcrumb={[
          { label: t("studio.title"), href: "/studio" },
          { label: storyRecord.title, href: `/studio/story/${storyRecord.id}` },
          { label: t("studio.chapterEditTitle") },
        ]}
      />

      {["draft", "rejected", "unpublished"].includes(chapterRecord.status) ? (
        <SubmitChapterButton storyId={storyRecord.id} chapterId={chapterRecord.id} />
      ) : null}
      {chapterRecord.reject_reason ? (
        <p className="text-sm text-destructive">{chapterRecord.reject_reason}</p>
      ) : null}

      <SectionCard>
        <ChapterForm storyId={storyRecord.id} chapter={chapterRecord} autosave={autosave} />
      </SectionCard>
    </div>
  );
}
