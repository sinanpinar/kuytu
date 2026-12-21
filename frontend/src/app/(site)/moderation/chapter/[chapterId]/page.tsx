import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { AiReviewCard } from "@/components/moderation/ai-review-card";
import { AuthorHistoryCard } from "@/components/moderation/author-history-card";
import { CaseActions } from "@/components/moderation/case-actions";
import { CaseHeader } from "@/components/moderation/case-header";
import { NotesFeed } from "@/components/moderation/notes-feed";
import { ReviewTimeline } from "@/components/moderation/review-timeline";
import { Badge } from "@/components/ui/badge";
import { StatusBadge } from "@/components/ui/status-badge";
import { getChapterContext } from "@/lib/api/moderation";
import { getSessionClaims, readAccessToken } from "@/lib/auth/session";
import { formatWordCount } from "@/lib/format";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";
import { AI_STATUS, CONTENT_STATUS, MODERATION_PRIORITY } from "@/lib/status";

type Props = { params: Promise<{ chapterId: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { chapterId } = await params;
  return noIndexMetadata(
    `${t("moderation.caseTitle")} #${chapterId}`,
    t("moderation.description"),
    `/moderation/chapter/${chapterId}`,
  );
}

/**
 * One chapter as a case. The page shares its components with the story case; the differences are
 * the breadcrumb (it hangs off the story), the chapter text block and the missing author
 * declaration (declarations belong to the story, not to a chapter) (ADR-141).
 */
export default async function ModerationChapterPage({ params }: Props) {
  const { chapterId } = await params;
  const id = Number.parseInt(chapterId, 10);
  if (!Number.isFinite(id) || id <= 0) notFound();

  const token = await readAccessToken();
  const context = token ? await getChapterContext(token, id) : null;
  if (!context) notFound();

  const claims = await getSessionClaims();
  const chapter = context.chapter;
  const latest = context.reviews?.[0] ?? null;
  const reviews = context.reviews ?? [];
  const notes = context.notes ?? [];
  const hits = context.banned_term_hits ?? [];
  const story = context.story;
  const assignedToId = chapter.assigned_to_id ?? null;
  const shadow = context.automation_mode === "shadow" || context.automation_mode === "assist";
  const chapterLabel = `${chapter.ordering}. ${chapter.title}`;

  return (
    <section className="flex flex-col gap-(--density-section)">
      {shadow ? (
        <div className="rounded-xl border border-border bg-muted/50 p-3">
          <h3 className="font-heading text-sm font-medium">{t("moderation.shadowMode")}</h3>
          <p className="text-sm text-muted-foreground">{t("moderation.shadowModeDescription")}</p>
        </div>
      ) : null}

      <CaseHeader
        breadcrumb={[
          { label: t("moderation.queueTitle"), href: "/moderation" },
          { label: story.title, href: `/moderation/story/${story.id}` },
          { label: chapterLabel },
        ]}
        eyebrow={t("moderation.targetKinds.chapter")}
        title={chapterLabel}
        description={chapter.content_warning ?? null}
        badges={
          <>
            <StatusBadge value={story.status} map={CONTENT_STATUS} />
            <StatusBadge value={chapter.status} map={CONTENT_STATUS} />
            {chapter.priority === "high" ? (
              <StatusBadge value={chapter.priority} map={MODERATION_PRIORITY} />
            ) : null}
            <StatusBadge value={chapter.ai_status} map={AI_STATUS} />
            {assignedToId ? (
              <Badge variant="outline">
                {t("moderation.claimedBy")} #{assignedToId}
              </Badge>
            ) : (
              <Badge variant="outline">{t("moderation.assignedUnassigned")}</Badge>
            )}
          </>
        }
        meta={
          <>
            <span>{t("moderation.story")}:</span>
            <Link href={`/moderation/story/${story.id}`} className="text-primary hover:underline">
              {story.title}
            </Link>
            <span aria-hidden="true">·</span>
            <span>{t("moderation.revisionLabel", { number: chapter.submission_revision })}</span>
            <span aria-hidden="true">·</span>
            <span>{formatWordCount(chapter.word_count)}</span>
            <span aria-hidden="true">·</span>
            <Link
              href={`/moderation/users/${story.author_id}`}
              className="hover:text-primary hover:underline"
            >
              {t("moderation.viewAuthor")} #{story.author_id}
            </Link>
          </>
        }
      />

      <div className="grid gap-4 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <div className="flex flex-col gap-4">
          <div className="flex flex-col gap-2">
            <h3 className="font-heading text-sm font-medium">{t("moderation.aiReviewTitle")}</h3>
            <AiReviewCard review={latest} />
          </div>

          <div className="flex flex-col gap-2">
            <h3 className="font-heading text-sm font-medium">{t("moderation.chapterContent")}</h3>
            <div className="max-h-[36rem] overflow-auto rounded-xl border border-border p-(--density-inset) whitespace-pre-wrap text-sm">
              {chapter.content}
            </div>
            {chapter.content_warning ? (
              <p className="text-xs text-muted-foreground">
                {t("moderation.chapterWarning")}: {chapter.content_warning}
              </p>
            ) : null}
          </div>

          <div className="flex flex-col gap-2">
            <h3 className="font-heading text-sm font-medium">{t("moderation.reviewTimeline")}</h3>
            <ReviewTimeline reviews={reviews} />
          </div>
        </div>

        <aside className="flex flex-col gap-4">
          <CaseActions
            targetType="chapter"
            targetId={id}
            revision={chapter.submission_revision}
            status={chapter.status}
            aiStatus={chapter.ai_status}
            assignedToId={assignedToId}
            currentUserId={claims.userId}
          />

          <section
            aria-labelledby="moderation-chapter-notes-title"
            className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)"
          >
            <h3 id="moderation-chapter-notes-title" className="font-heading text-sm font-medium">
              {t("moderation.notes")}
            </h3>
            <NotesFeed notes={notes} />
          </section>

          <AuthorHistoryCard
            authorId={story.author_id}
            history={context.author_history}
            hits={hits}
          />

          <Link href="/moderation" className="text-xs text-muted-foreground hover:text-primary">
            ← {t("moderation.queueTitle")}
          </Link>
        </aside>
      </div>
    </section>
  );
}
