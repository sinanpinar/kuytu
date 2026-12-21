import Link from "next/link";

import { QueueActions } from "@/components/moderation/queue-actions";
import { Badge } from "@/components/ui/badge";
import { StatusBadge } from "@/components/ui/status-badge";
import type { ModerationQueueItem } from "@/lib/api/moderation";
import { formatDate, formatDateTime, formatWordCount } from "@/lib/format";
import { t, type MessagePath } from "@/lib/i18n";
import {
  AI_STATUS,
  CONTENT_STATUS,
  MODERATION_PRIORITY,
  REPORT_STATUS,
  REVIEW_DECISION,
  TARGET_KIND,
} from "@/lib/status";

/** The three report kinds as the word a row's title starts with. */
const REPORT_KIND_LABEL: Record<string, MessagePath> = {
  content: "moderation.reportKinds.content",
  copyright: "moderation.reportKinds.copyright",
  error: "moderation.reportKinds.error",
};

/**
 * One row of the review queue.
 *
 * The row moved out of the page so the queue page reads as composition, and four things changed
 * with it (ADR-141): the target type is a word and not `item.target_type`, a report links to its
 * **case** page (it used to open the inbox list), the author id links to the user's sanction page,
 * and a chapter case gets the same decision actions a story case had.
 */
export function QueueItem({
  item,
  currentUserId,
}: {
  item: ModerationQueueItem;
  currentUserId: number | null;
}) {
  const isReport = item.target_type === "report";
  const isChapter = item.target_type === "chapter";
  const reportKind = item.report_kind ?? "content";
  const href = isChapter
    ? `/moderation/chapter/${item.chapter_id ?? item.id}`
    : isReport
      ? `/moderation/reports/${reportKind}/${item.report_id ?? item.id}`
      : `/moderation/story/${item.id}`;

  const title = isReport
    ? `${t(REPORT_KIND_LABEL[reportKind] ?? "moderation.targetKinds.report")} #${item.report_id ?? item.id}`
    : item.title;
  const old = item.age_hours !== null && item.age_hours !== undefined && item.age_hours > 24;
  const ageKnown = item.age_hours !== null && item.age_hours !== undefined;
  const decision = item.latest_review?.decision ?? null;

  return (
    <li className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)">
      <div className="flex flex-wrap items-center gap-2">
        <StatusBadge value={item.target_type} map={TARGET_KIND} />
        <StatusBadge value={item.status} map={isReport ? REPORT_STATUS : CONTENT_STATUS} />
        {item.priority === "high" ? (
          <StatusBadge value={item.priority} map={MODERATION_PRIORITY} />
        ) : null}
        {ageKnown ? (
          <Badge variant={old ? "destructive" : "outline"}>
            {old
              ? t("moderation.ageOverADay")
              : `${Math.round(item.age_hours ?? 0)} ${t("moderation.ageHours")}`}
          </Badge>
        ) : null}
        <StatusBadge value={item.ai_status} map={AI_STATUS} />
        {item.author_shadow_banned ? (
          <Badge variant="destructive">{t("moderation.shadowBanned")}</Badge>
        ) : null}
        {item.assigned_to_id ? (
          <Badge variant="outline">
            {t("moderation.claimedBy")} #{item.assigned_to_id}
          </Badge>
        ) : null}
      </div>

      <div className="flex flex-col gap-1">
        {item.story_title && isChapter ? (
          <span className="text-xs text-muted-foreground">{item.story_title}</span>
        ) : null}
        <Link href={href} className="font-heading text-base font-medium hover:text-primary">
          {title}
        </Link>
        {item.description ? (
          <p className="line-clamp-2 text-sm text-muted-foreground">{item.description}</p>
        ) : null}
        <span className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground">
          <span className="font-mono">#{item.report_id ?? item.id}</span>
          <span aria-hidden="true">·</span>
          {item.author_id === null || item.author_id === undefined ? (
            <span>{t("moderation.anonymousReporter")}</span>
          ) : (
            <Link
              href={`/moderation/users/${item.author_id}`}
              className="hover:text-primary hover:underline"
            >
              #{item.author_id}
            </Link>
          )}
          {item.word_count > 0 ? (
            <>
              <span aria-hidden="true">·</span>
              <span>{formatWordCount(item.word_count)}</span>
            </>
          ) : null}
          {item.submitted_at ? (
            <>
              <span aria-hidden="true">·</span>
              <time dateTime={item.submitted_at} title={formatDateTime(item.submitted_at)}>
                {t("moderation.submitted")} {formatDate(item.submitted_at)}
              </time>
            </>
          ) : null}
        </span>
        {decision ? (
          <span className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
            <span>{t("moderation.aiReviewTitle")}:</span>
            <StatusBadge value={decision} map={REVIEW_DECISION} />
            {item.latest_review?.confidence != null ? (
              <span className="tabular-nums">
                {Math.round(item.latest_review.confidence * 100)}%
              </span>
            ) : null}
          </span>
        ) : null}
      </div>

      {isReport ? (
        <div className="border-t border-border pt-(--density-gap)">
          <Link
            href={href}
            className="text-xs font-medium text-primary underline underline-offset-4 hover:text-primary/80"
          >
            {t("moderation.openCase")}
          </Link>
        </div>
      ) : (
        <div className="border-t border-border pt-(--density-gap)">
          <QueueActions
            targetType={isChapter ? "chapter" : "story"}
            targetId={isChapter ? (item.chapter_id ?? item.id) : item.id}
            status={item.status}
            aiStatus={item.ai_status}
            assignedToId={item.assigned_to_id ?? null}
            currentUserId={currentUserId}
          />
        </div>
      )}
    </li>
  );
}
