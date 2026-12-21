"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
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
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";

type Target = "story" | "chapter";

type Props = {
  targetType: Target;
  targetId: number;
  revision: number;
  status: string;
  aiStatus: string;
  assignedToId: number | null;
  currentUserId: number | null;
};

/** Claim/release, note and the human decision form for one case. */
export function CaseActions({
  targetType,
  targetId,
  revision,
  status,
  aiStatus,
  assignedToId,
  currentUserId,
}: Props) {
  const router = useRouter();
  const [note, setNote] = useState("");
  const [reason, setReason] = useState("");
  const [reopenReason, setReopenReason] = useState("");
  const [pending, setPending] = useState<string | null>(null);

  async function refreshAfter(ok: boolean, message: string) {
    setPending(null);
    if (!ok) {
      toast.error(message);
      return;
    }
    toast.success(message);
    setNote("");
    setReason("");
    setReopenReason("");
    router.refresh();
  }

  async function claim() {
    setPending("claim");
    const result =
      targetType === "story"
        ? await browserApi.POST("/api/v1/moderation/queue/{story_id}/claim", {
            params: { path: { story_id: targetId } },
          })
        : await browserApi.POST("/api/v1/moderation/chapters/{chapter_id}/claim", {
            params: { path: { chapter_id: targetId } },
          });
    await refreshAfter(result.response.ok, mutationFailure(result.response, result.error).message);
  }

  async function release() {
    setPending("release");
    const result =
      targetType === "story"
        ? await browserApi.POST("/api/v1/moderation/queue/{story_id}/release", {
            params: { path: { story_id: targetId } },
          })
        : await browserApi.POST("/api/v1/moderation/chapters/{chapter_id}/release", {
            params: { path: { chapter_id: targetId } },
          });
    await refreshAfter(result.response.ok, mutationFailure(result.response, result.error).message);
  }

  async function addNote() {
    if (!note.trim()) return;
    setPending("note");
    const result = await browserApi.POST("/api/v1/moderation/notes", {
      body: {
        target_type: targetType,
        target_id: targetId,
        kind: "note",
        body: note.trim(),
      },
    });
    await refreshAfter(result.response.ok, t("moderation.noteAdded"));
  }

  async function decide(decision: "approve" | "reject") {
    if (decision === "reject" && !reason.trim()) {
      toast.error(t("moderation.reasonHint"));
      return;
    }
    setPending(decision);
    const result =
      targetType === "story"
        ? decision === "approve"
          ? await browserApi.POST("/api/v1/moderation/queue/{story_id}/approve", {
              params: { path: { story_id: targetId } },
              body: { expected_revision: revision },
            })
          : await browserApi.POST("/api/v1/moderation/queue/{story_id}/reject", {
              params: { path: { story_id: targetId } },
              body: { expected_revision: revision, reason: reason.trim() },
            })
        : decision === "approve"
          ? await browserApi.POST("/api/v1/moderation/chapters/{chapter_id}/approve", {
              params: { path: { chapter_id: targetId } },
              body: { expected_revision: revision },
            })
          : await browserApi.POST("/api/v1/moderation/chapters/{chapter_id}/reject", {
              params: { path: { chapter_id: targetId } },
              body: { expected_revision: revision, reason: reason.trim() },
            });
    await refreshAfter(result.response.ok, mutationFailure(result.response, result.error).message);
  }

  async function reopen() {
    if (!reopenReason.trim()) return;
    setPending("reopen");
    const result =
      targetType === "story"
        ? await browserApi.POST("/api/v1/moderation/queue/{story_id}/reopen", {
            params: { path: { story_id: targetId } },
            body: { reason: reopenReason.trim() },
          })
        : await browserApi.POST("/api/v1/moderation/chapters/{chapter_id}/reopen", {
            params: { path: { chapter_id: targetId } },
            body: { reason: reopenReason.trim() },
          });
    await refreshAfter(result.response.ok, mutationFailure(result.response, result.error).message);
  }

  /**
   * Take live content down from the case page.
   *
   * The queue row already offered this, but the context page (where a moderator actually reads the
   * text) only had approve/reject — so a published story or chapter could not be removed from the
   * screen that showed why it should be. The reason is mandatory, as the backend requires.
   */
  async function unpublish() {
    if (!reason.trim()) {
      toast.error(t("moderation.reasonHint"));
      return;
    }
    setPending("unpublish");
    const result =
      targetType === "story"
        ? await browserApi.POST("/api/v1/moderation/queue/{story_id}/unpublish", {
            params: { path: { story_id: targetId } },
            body: { reason: reason.trim(), expected_revision: revision },
          })
        : await browserApi.POST("/api/v1/moderation/chapters/{chapter_id}/unpublish", {
            params: { path: { chapter_id: targetId } },
            body: { reason: reason.trim(), expected_revision: revision },
          });
    await refreshAfter(result.response.ok, mutationFailure(result.response, result.error).message);
  }

  const isMine = currentUserId !== null && assignedToId === currentUserId;
  const autoDecided = aiStatus === "auto_approved" || aiStatus === "auto_rejected";

  return (
    <div className="flex flex-col gap-4 rounded-xl border border-border p-(--density-inset)">
      <div className="flex flex-wrap items-center gap-2">
        {assignedToId === null ? (
          <Button size="sm" disabled={pending !== null} onClick={() => void claim()}>
            {t("moderation.claim")}
          </Button>
        ) : isMine ? (
          <Button
            size="sm"
            variant="outline"
            disabled={pending !== null}
            onClick={() => void release()}
          >
            {t("moderation.release")}
          </Button>
        ) : (
          <span className="text-xs text-muted-foreground">
            {t("moderation.claimedBy")} #{assignedToId}
          </span>
        )}
        {autoDecided ? (
          <span className="rounded-full border border-destructive/50 px-2 py-0.5 text-xs text-destructive">
            {t("moderation.reopen")}
          </span>
        ) : null}
      </div>

      {autoDecided ? (
        <div className="flex flex-col gap-1">
          <Label htmlFor={`reopen-${targetType}-${targetId}`}>{t("moderation.reopenReason")}</Label>
          <div className="flex flex-wrap gap-2">
            <Input
              id={`reopen-${targetType}-${targetId}`}
              value={reopenReason}
              onChange={(event) => setReopenReason(event.target.value)}
              className="min-w-56 flex-1"
            />
            <Button
              size="sm"
              variant="destructive"
              disabled={pending !== null || !reopenReason.trim()}
              onClick={() => void reopen()}
            >
              {t("moderation.reopen")}
            </Button>
          </div>
        </div>
      ) : null}

      {status === "published" ? (
        <div className="flex flex-col gap-1">
          <Label htmlFor={`unpublish-reason-${targetType}-${targetId}`}>
            {t("moderation.reason")}
          </Label>
          <div className="flex flex-wrap gap-2">
            <Input
              id={`unpublish-reason-${targetType}-${targetId}`}
              value={reason}
              onChange={(event) => setReason(event.target.value)}
              placeholder={t("moderation.reasonHint")}
              className="min-w-56 flex-1"
            />
            <AlertDialog>
              <AlertDialogTrigger
                render={
                  <Button
                    size="sm"
                    variant="destructive"
                    disabled={pending !== null || !reason.trim()}
                  >
                    {pending === "unpublish"
                      ? t("moderation.unpublishing")
                      : targetType === "story"
                        ? t("moderation.unpublish")
                        : t("moderation.unpublishChapter")}
                  </Button>
                }
              />
              <AlertDialogContent>
                <AlertDialogHeader>
                  <AlertDialogTitle>
                    {t(
                      targetType === "story"
                        ? "moderation.unpublishConfirmTitle"
                        : "moderation.unpublishChapterConfirmTitle",
                    )}
                  </AlertDialogTitle>
                  <AlertDialogDescription>
                    {t(
                      targetType === "story"
                        ? "moderation.unpublishConfirmDescription"
                        : "moderation.unpublishChapterConfirmDescription",
                    )}
                  </AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                  <AlertDialogCancel>{t("reader.cancel")}</AlertDialogCancel>
                  <AlertDialogAction onClick={() => void unpublish()}>
                    {t("moderation.unpublish")}
                  </AlertDialogAction>
                </AlertDialogFooter>
              </AlertDialogContent>
            </AlertDialog>
          </div>
        </div>
      ) : null}

      <div className="flex flex-col gap-1">
        <Label htmlFor={`note-${targetType}-${targetId}`}>{t("moderation.notes")}</Label>
        <Textarea
          id={`note-${targetType}-${targetId}`}
          value={note}
          placeholder={t("moderation.notePlaceholder")}
          onChange={(event) => setNote(event.target.value)}
        />
        <div>
          <Button
            size="sm"
            variant="outline"
            disabled={pending !== null || !note.trim()}
            onClick={() => void addNote()}
          >
            {t("moderation.addNote")}
          </Button>
        </div>
      </div>

      {status === "pending_review" || status === "unpublished" ? (
        <div className="flex flex-col gap-2">
          <div className="flex flex-wrap gap-2">
            <Button size="sm" disabled={pending !== null} onClick={() => void decide("approve")}>
              {t("moderation.approveHuman")}
            </Button>
          </div>
          <div className="flex flex-col gap-1">
            <Label htmlFor={`reason-${targetType}-${targetId}`}>{t("moderation.reason")}</Label>
            <Input
              id={`reason-${targetType}-${targetId}`}
              value={reason}
              onChange={(event) => setReason(event.target.value)}
            />
            <span className="text-xs text-muted-foreground">{t("moderation.reasonHint")}</span>
          </div>
          <div className="flex flex-wrap gap-2">
            <Button
              size="sm"
              variant="destructive"
              disabled={pending !== null || !reason.trim()}
              onClick={() => void decide("reject")}
            >
              {t("moderation.rejectHuman")}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={pending !== null || !note.trim()}
              onClick={() => void addNote()}
            >
              {t("moderation.keepWaiting")}
            </Button>
          </div>
        </div>
      ) : null}
    </div>
  );
}
