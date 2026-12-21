import { PlusIcon } from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { StudioChapterList } from "@/components/studio/chapter-list";
import { StoryDangerZone } from "@/components/studio/story-actions";
import { StoryForm } from "@/components/studio/story-form";
import { StoryGuidance } from "@/components/studio/story-guidance";
import { StoryHeader } from "@/components/studio/story-header";
import { StoryStatusCard } from "@/components/studio/story-status-card";
import { StudioRecorder } from "@/components/studio/studio-recorder";
import { Badge } from "@/components/ui/badge";
import { buttonVariants } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { getCategories, getTags } from "@/lib/api/catalog";
import { getStudioChapters, getStudioStory } from "@/lib/api/studio";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";
import { cn } from "@/lib/utils";

type Props = { params: Promise<{ storyId: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("studio.detailsTitle"), t("studio.description"), "/studio");
}

function parseId(raw: string): number | null {
  const value = Number.parseInt(raw, 10);
  return Number.isFinite(value) && value > 0 ? value : null;
}

/** Story workspace: status, details and the chapter list. Only the author can open it. */
export default async function StudioStoryPage({ params }: Props) {
  const { storyId } = await params;
  const id = parseId(storyId);
  if (!id) notFound();

  const user = await requireUser(`/studio/story/${id}`);
  const token = await readAccessToken();
  if (!token) notFound();

  const story = await getStudioStory(token, id);
  // The API answers 404 for unpublished stories unless the caller is the author or staff;
  // the author check stays here so a malformed response can never leak someone else's draft.
  if (!story || story.author_id !== user.id) notFound();

  const [chapters, categories, tags] = await Promise.all([
    getStudioChapters(token, id),
    getCategories(),
    getTags(),
  ]);

  // An unpublished story is editable again: the author can fix it and publish a new revision.
  const editable = ["draft", "rejected", "unpublished"].includes(story.status);
  const lockHint =
    story.status === "published"
      ? t("studio.editLockedPublished")
      : story.status === "pending_review"
        ? t("studio.editLockedInReview")
        : t("studio.editLocked");

  return (
    <div className="flex flex-col gap-(--density-section)">
      <StudioRecorder storyId={story.id} title={story.title} status={story.status} />

      <StoryHeader story={story} chapterCount={chapters.length} />

      <div className="grid gap-(--density-section) lg:grid-cols-[minmax(0,1fr)_20rem] lg:items-start">
        <div className="flex min-w-0 flex-col gap-(--density-section)">
          <StoryGuidance story={story} chapterCount={chapters.length} />

          <Card>
            <CardHeader className="border-b">
              <CardTitle>{t("studio.detailsTitle")}</CardTitle>
              <CardDescription>
                {editable ? t("studio.detailsEditableHint") : lockHint}
              </CardDescription>
            </CardHeader>
            <CardContent className="pt-(--card-spacing)">
              <StoryForm
                story={story}
                editable={editable}
                // Both lists come from the public catalogue endpoints, which answer active records
                // only — a retired record the draft still carries is therefore absent here, and
                // `StoryForm` drops it from the checked set instead of sending an id the author
                // cannot untick (B-85).
                categories={categories}
                tags={tags}
              />
            </CardContent>
          </Card>

          <Card>
            <CardHeader className="border-b">
              <CardTitle className="flex flex-wrap items-center gap-2">
                {t("studio.chaptersTitle")}
                <Badge variant="secondary">{chapters.length}</Badge>
              </CardTitle>
              <CardDescription>{t("studio.chaptersHint")}</CardDescription>
              {editable ? (
                <CardAction>
                  <Link
                    href={`/studio/story/${story.id}/chapter/new`}
                    className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
                  >
                    <PlusIcon aria-hidden="true" />
                    {t("studio.addChapter")}
                  </Link>
                </CardAction>
              ) : null}
            </CardHeader>
            <CardContent className="pt-(--card-spacing)">
              <StudioChapterList storyId={story.id} chapters={chapters} />
            </CardContent>
          </Card>
        </div>

        <aside className="flex flex-col gap-(--density-gap) lg:sticky lg:top-24">
          <StoryStatusCard story={story} chapterCount={chapters.length} />
          <StoryDangerZone storyId={story.id} status={story.status} />
        </aside>
      </div>
    </div>
  );
}
