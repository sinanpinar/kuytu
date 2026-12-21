import { ChevronRightIcon } from "lucide-react";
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
import { buttonVariants } from "@/components/ui/button";
import { StatusBadge } from "@/components/ui/status-badge";
import { getStoryContext } from "@/lib/api/moderation";
import { getSessionClaims, readAccessToken } from "@/lib/auth/session";
import { formatNumber, formatWordCount } from "@/lib/format";
import { t } from "@/lib/i18n";
import { storyPath } from "@/lib/paths";
import { noIndexMetadata } from "@/lib/seo";
import { AI_STATUS, CONTENT_STATUS, MODERATION_PRIORITY } from "@/lib/status";
import { cn } from "@/lib/utils";

type Props = { params: Promise<{ storyId: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { storyId } = await params;
  return noIndexMetadata(
    `${t("moderation.caseTitle")} #${storyId}`,
    t("moderation.description"),
    `/moderation/story/${storyId}`,
  );
}

/**
 * The story case: the whole bundle a moderator decides on — the AI review, every chapter with its
 * own case link, the review timeline, the notes, the author's history and the decision panel.
 *
 * The page carried raw `revision`, `author history: #id`, an untranslated `dl` of author counts
 * and a `<details>` whose summary read "Chapters" (ADR-141); all of it now goes through the
 * shared case components and the message catalogue.
 */
export default async function ModerationStoryPage({ params }: Props) {
  const { storyId } = await params;
  const id = Number.parseInt(storyId, 10);
  if (!Number.isFinite(id) || id <= 0) notFound();

  const token = await readAccessToken();
  const context = token ? await getStoryContext(token, id) : null;
  if (!context) notFound();

  const claims = await getSessionClaims();
  const story = context.story as Record<string, unknown>;
  const title = String(story.title ?? "");
  const status = String(story.status ?? "");
  const authorId = typeof story.author_id === "number" ? story.author_id : null;
  const categories = Array.isArray(story.categories)
    ? (story.categories as Array<Record<string, unknown>>)
    : [];
  const latest = context.reviews?.[0] ?? null;
  const chapters = context.chapters ?? [];
  const reviews = context.reviews ?? [];
  const notes = context.notes ?? [];
  const hits = context.banned_term_hits ?? [];
  const assignedToId = context.case.assigned_to_id ?? null;
  const shadow = context.automation_mode === "shadow" || context.automation_mode === "assist";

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
          { label: title || `#${id}` },
        ]}
        eyebrow={t("moderation.targetKinds.story")}
        title={title}
        description={story.description ? String(story.description) : null}
        badges={
          <>
            <StatusBadge value={status} map={CONTENT_STATUS} />
            {context.case.priority === "high" ? (
              <StatusBadge value={context.case.priority} map={MODERATION_PRIORITY} />
            ) : null}
            <StatusBadge value={context.case.ai_status} map={AI_STATUS} />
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
            <span>{t("moderation.revisionLabel", { number: context.submission_revision })}</span>
            <span aria-hidden="true">·</span>
            {authorId ? (
              <Link
                href={`/moderation/users/${authorId}`}
                className="hover:text-primary hover:underline"
              >
                {t("moderation.viewAuthor")} #{authorId}
              </Link>
            ) : (
              <span>{t("moderation.anonymousReporter")}</span>
            )}
            {categories.length > 0 ? (
              <>
                <span aria-hidden="true">·</span>
                <span>{categories.map((category) => String(category.name ?? "")).join(", ")}</span>
              </>
            ) : null}
            <span aria-hidden="true">·</span>
            <span>{formatWordCount(Number(story.word_count ?? 0))}</span>
            {status === "published" ? (
              <>
                <span aria-hidden="true">·</span>
                <Link href={storyPath(id, title)} className="text-primary hover:underline">
                  {t("moderation.viewPublicPage")}
                </Link>
              </>
            ) : null}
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
            <h3 className="flex items-center gap-2 font-heading text-sm font-medium">
              {t("moderation.chapters")}
              <Badge variant="secondary">{formatNumber(chapters.length)}</Badge>
            </h3>
            <ul className="flex flex-col gap-3">
              {chapters.map((chapter) => (
                <li
                  key={chapter.id}
                  className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <StatusBadge value={chapter.status} map={CONTENT_STATUS} />
                    {chapter.priority === "high" ? (
                      <StatusBadge value={chapter.priority} map={MODERATION_PRIORITY} />
                    ) : null}
                    <StatusBadge value={chapter.ai_status} map={AI_STATUS} />
                    <span className="text-xs text-muted-foreground">
                      #{chapter.id} · {formatWordCount(chapter.word_count)}
                    </span>
                  </div>
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <h4 className="font-heading text-sm font-medium">
                      <Link
                        href={`/moderation/chapter/${chapter.id}`}
                        className="hover:text-primary"
                      >
                        {chapter.ordering}. {chapter.title}
                      </Link>
                    </h4>
                    <Link
                      href={`/moderation/chapter/${chapter.id}`}
                      className={cn(buttonVariants({ variant: "outline", size: "xs" }))}
                    >
                      {t("moderation.openCase")}
                      <ChevronRightIcon aria-hidden="true" />
                    </Link>
                  </div>
                  {chapter.reject_reason ? (
                    <p className="text-xs text-destructive">{chapter.reject_reason}</p>
                  ) : null}
                  {chapter.content_warning ? (
                    <p className="text-xs text-muted-foreground">
                      {t("moderation.chapterWarning")}: {chapter.content_warning}
                    </p>
                  ) : null}
                  <details>
                    <summary className="cursor-pointer text-xs text-muted-foreground">
                      {t("moderation.readChapter")}
                    </summary>
                    <div className="mt-2 max-h-96 overflow-auto whitespace-pre-wrap rounded-lg bg-muted/40 p-3 text-sm">
                      {chapter.content}
                    </div>
                  </details>
                </li>
              ))}
            </ul>
          </div>

          <div className="flex flex-col gap-2">
            <h3 className="font-heading text-sm font-medium">{t("moderation.reviewTimeline")}</h3>
            <ReviewTimeline reviews={reviews} />
          </div>
        </div>

        <aside className="flex flex-col gap-4">
          <CaseActions
            targetType="story"
            targetId={id}
            revision={context.submission_revision}
            status={status}
            aiStatus={context.case.ai_status}
            assignedToId={assignedToId}
            currentUserId={claims.userId}
          />

          <section
            aria-labelledby="moderation-story-notes-title"
            className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)"
          >
            <h3 id="moderation-story-notes-title" className="font-heading text-sm font-medium">
              {t("moderation.notes")}
            </h3>
            <NotesFeed notes={notes} />
          </section>

          <AuthorHistoryCard
            authorId={authorId}
            history={context.author_history}
            declaration={context.author_declaration}
            hits={hits}
            showDeclaration
          />

          <Link href="/moderation" className="text-xs text-muted-foreground hover:text-primary">
            ← {t("moderation.queueTitle")}
          </Link>
        </aside>
      </div>
    </section>
  );
}
