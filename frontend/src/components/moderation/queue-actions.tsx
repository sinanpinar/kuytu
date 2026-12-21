"use client";

import { Loader2Icon } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t, type MessagePath } from "@/lib/i18n";

type Action = "approve" | "reject" | "unpublish" | "claim" | "release";
type Target = "story" | "chapter";

/**
 * The story queue and the chapter queue expose the same five actions under different paths
 * (ADR-141); the four tables below keep each pair next to its sibling rather than in a string
 * concatenation.
 */
const STORY_PATHS = {
  approve: "/api/v1/moderation/queue/{story_id}/approve",
  reject: "/api/v1/moderation/queue/{story_id}/reject",
  unpublish: "/api/v1/moderation/queue/{story_id}/unpublish",
  claim: "/api/v1/moderation/queue/{story_id}/claim",
  release: "/api/v1/moderation/queue/{story_id}/release",
} as const;

const CHAPTER_PATHS = {
  approve: "/api/v1/moderation/chapters/{chapter_id}/approve",
  reject: "/api/v1/moderation/chapters/{chapter_id}/reject",
  unpublish: "/api/v1/moderation/chapters/{chapter_id}/unpublish",
  claim: "/api/v1/moderation/chapters/{chapter_id}/claim",
  release: "/api/v1/moderation/chapters/{chapter_id}/release",
} as const;

/** What the operator reads afterwards: a story approval is not a sanction (ADR-141). */
const SUCCESS: Record<Target, Partial<Record<Action, MessagePath>>> = {
  story: {
    approve: "moderation.approved",
    reject: "moderation.rejected",
    unpublish: "moderation.unpublished",
    claim: "moderation.claimed",
    release: "moderation.released",
  },
  chapter: {
    approve: "moderation.chapterApproved",
    reject: "moderation.chapterRejected",
    unpublish: "moderation.chapterUnpublished",
    claim: "moderation.claimed",
    release: "moderation.released",
  },
};

/** Approve, reject, unpublish, claim or release one story or chapter case. */
export function QueueActions({
  targetType = "story",
  targetId,
  status,
  aiStatus = null,
  assignedToId = null,
  currentUserId = null,
}: {
  targetType?: Target;
  targetId: number;
  status: string;
  aiStatus?: string | null;
  assignedToId?: number | null;
  currentUserId?: number | null;
}) {
  const router = useRouter();
  const [reason, setReason] = useState("");
  const [pending, setPending] = useState<Action | null>(null);
  const [done, setDone] = useState(false);

  const canReview = status === "pending_review";
  const canUnpublish = status === "published";
  const openCase = canReview || aiStatus === "needs_human" || aiStatus === "error";
  const canClaim = !assignedToId && openCase;
  const canRelease = Boolean(
    assignedToId && currentUserId && assignedToId === currentUserId && openCase,
  );

  async function run(action: Action) {
    if (pending) return;
    setPending(action);
    const needsReason = action === "reject" || action === "unpublish";
    const body = needsReason ? { reason: reason.trim() } : undefined;

    const result =
      targetType === "story"
        ? await browserApi.POST(STORY_PATHS[action], {
            params: { path: { story_id: targetId } },
            ...(body ? { body } : {}),
          })
        : await browserApi.POST(CHAPTER_PATHS[action], {
            params: { path: { chapter_id: targetId } },
            ...(body ? { body } : {}),
          });

    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      setPending(null);
      return;
    }

    toast.success(t(SUCCESS[targetType][action] ?? "moderation.sanctionDone"));
    setPending(null);
    setReason("");
    setDone(true);
    router.refresh();
  }

  function dialog(
    action: "approve" | "reject" | "unpublish",
    label: string,
    title: string,
    description: string,
  ) {
    const needsReason = action !== "approve";
    const busy = pending === action;

    return (
      <AlertDialog
        onOpenChange={(open) => {
          if (!open && !busy) setReason("");
        }}
      >
        <AlertDialogTrigger
          render={
            <Button
              size="sm"
              variant={action === "approve" ? "default" : "outline"}
              disabled={pending !== null || done}
            >
              {label}
            </Button>
          }
        />
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{title}</AlertDialogTitle>
            <AlertDialogDescription>{description}</AlertDialogDescription>
          </AlertDialogHeader>

          {needsReason ? (
            <div className="flex flex-col gap-1.5">
              <Label htmlFor={`reason-${targetType}-${targetId}-${action}`}>
                {t("moderation.reason")}
              </Label>
              <Textarea
                id={`reason-${targetType}-${targetId}-${action}`}
                rows={3}
                value={reason}
                disabled={busy}
                onChange={(event) => setReason(event.target.value)}
              />
              <span className="text-xs text-muted-foreground">{t("moderation.reasonHint")}</span>
            </div>
          ) : null}

          <AlertDialogFooter>
            <AlertDialogCancel disabled={busy}>{t("reader.cancel")}</AlertDialogCancel>
            <AlertDialogAction
              disabled={busy || (needsReason && reason.trim().length === 0)}
              onClick={() => void run(action)}
            >
              {busy ? (
                <>
                  <Loader2Icon aria-hidden="true" className="animate-spin" />
                  {t("studio.saving")}
                </>
              ) : (
                label
              )}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    );
  }

  if (done) {
    return (
      <span className="text-xs text-muted-foreground" role="status">
        {t("moderation.doneRefreshing")}
      </span>
    );
  }

  const isChapter = targetType === "chapter";
  const hasDecision = canReview || canUnpublish;

  return (
    <div className="flex flex-wrap items-center gap-2">
      {canReview
        ? dialog(
            "approve",
            t("moderation.approve"),
            t(
              isChapter
                ? "moderation.approveChapterConfirmTitle"
                : "moderation.approveConfirmTitle",
            ),
            t(
              isChapter
                ? "moderation.approveChapterConfirmDescription"
                : "moderation.approveConfirmDescription",
            ),
          )
        : null}
      {canReview
        ? dialog(
            "reject",
            t("moderation.reject"),
            t(isChapter ? "moderation.rejectChapterConfirmTitle" : "moderation.rejectConfirmTitle"),
            t(
              isChapter
                ? "moderation.rejectChapterConfirmDescription"
                : "moderation.rejectConfirmDescription",
            ),
          )
        : null}
      {canUnpublish
        ? dialog(
            "unpublish",
            t("moderation.unpublish"),
            t(
              isChapter
                ? "moderation.unpublishChapterConfirmTitle"
                : "moderation.unpublishConfirmTitle",
            ),
            t(
              isChapter
                ? "moderation.unpublishChapterConfirmDescription"
                : "moderation.unpublishConfirmDescription",
            ),
          )
        : null}

      {canClaim ? (
        <Button
          size="sm"
          variant="outline"
          disabled={pending !== null}
          onClick={() => void run("claim")}
        >
          {pending === "claim" ? <Loader2Icon aria-hidden="true" className="animate-spin" /> : null}
          {t("moderation.claim")}
        </Button>
      ) : null}
      {canRelease ? (
        <Button
          size="sm"
          variant="ghost"
          disabled={pending !== null}
          onClick={() => void run("release")}
        >
          {pending === "release" ? (
            <Loader2Icon aria-hidden="true" className="animate-spin" />
          ) : null}
          {t("moderation.release")}
        </Button>
      ) : null}

      {!hasDecision && !canClaim && !canRelease ? (
        <span className="text-xs text-muted-foreground">{t("moderation.noActions")}</span>
      ) : null}
    </div>
  );
}
