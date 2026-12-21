"use client";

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
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t, type MessagePath } from "@/lib/i18n";

type Action = "submit" | "withdraw" | "unpublish" | "delete";

const CONFIRM: Record<
  Action,
  { title: MessagePath; description: MessagePath; action: MessagePath }
> = {
  submit: {
    title: "studio.submitConfirmTitle",
    description: "studio.submitConfirmDescription",
    action: "studio.submitConfirm",
  },
  withdraw: {
    title: "studio.withdrawConfirmTitle",
    description: "studio.withdrawConfirmDescription",
    action: "studio.withdrawConfirm",
  },
  unpublish: {
    title: "studio.unpublishConfirmTitle",
    description: "studio.unpublishConfirmDescription",
    action: "studio.unpublishConfirm",
  },
  delete: {
    title: "studio.deleteChapterConfirmTitle",
    description: "studio.deleteChapterConfirm",
    action: "studio.deleteChapterConfirmAction",
  },
};

const SUCCESS: Record<Action, MessagePath> = {
  submit: "studio.submitted",
  withdraw: "studio.withdrawn",
  unpublish: "studio.unpublished",
  delete: "studio.chapterDeleted",
};

/** Per-row chapter transitions; buttons live outside the link so navigation stays unambiguous. */
export function ChapterActions({
  storyId,
  chapterId,
  status,
}: {
  storyId: number;
  chapterId: number;
  status: string;
}) {
  const router = useRouter();
  const [pendingAction, setPendingAction] = useState<Action | null>(null);
  const [pending, setPending] = useState(false);

  const canSubmit = ["draft", "rejected", "unpublished"].includes(status);
  const canWithdraw = status === "pending_review";
  const canUnpublish = status === "published";
  const canDelete = ["draft", "rejected", "unpublished"].includes(status);

  async function run(action: Action) {
    setPending(true);
    const params = { path: { story_id: storyId, chapter_id: chapterId } };
    const result =
      action === "delete"
        ? await browserApi.DELETE("/api/v1/stories/{story_id}/chapters/{chapter_id}", {
            params,
          })
        : action === "submit"
          ? await browserApi.POST("/api/v1/stories/{story_id}/chapters/{chapter_id}/submit", {
              params,
            })
          : action === "withdraw"
            ? await browserApi.POST("/api/v1/stories/{story_id}/chapters/{chapter_id}/withdraw", {
                params,
              })
            : await browserApi.POST("/api/v1/stories/{story_id}/chapters/{chapter_id}/unpublish", {
                params,
              });

    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      setPending(false);
      setPendingAction(null);
      return;
    }

    toast.success(t(SUCCESS[action]));
    setPending(false);
    setPendingAction(null);
    router.refresh();
  }

  return (
    <span className="flex shrink-0 items-center gap-1">
      {canSubmit ? (
        <Button size="sm" variant="ghost" onClick={() => setPendingAction("submit")}>
          {t("studio.submit")}
        </Button>
      ) : null}
      {canWithdraw ? (
        <Button size="sm" variant="ghost" onClick={() => setPendingAction("withdraw")}>
          {t("studio.withdraw")}
        </Button>
      ) : null}
      {canUnpublish ? (
        <Button size="sm" variant="ghost" onClick={() => setPendingAction("unpublish")}>
          {t("studio.unpublish")}
        </Button>
      ) : null}
      {canDelete ? (
        <Button
          size="sm"
          variant="ghost"
          className="text-destructive"
          onClick={() => setPendingAction("delete")}
        >
          {t("studio.delete")}
        </Button>
      ) : null}

      <AlertDialog
        open={pendingAction !== null}
        onOpenChange={(open) => {
          if (!open && !pending) setPendingAction(null);
        }}
      >
        <AlertDialogContent>
          {pendingAction ? (
            <>
              <AlertDialogHeader>
                <AlertDialogTitle>{t(CONFIRM[pendingAction].title)}</AlertDialogTitle>
                <AlertDialogDescription>
                  {t(CONFIRM[pendingAction].description)}
                </AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter>
                <AlertDialogCancel disabled={pending}>{t("reader.cancel")}</AlertDialogCancel>
                <AlertDialogAction disabled={pending} onClick={() => void run(pendingAction)}>
                  {pending ? t("studio.saving") : t(CONFIRM[pendingAction].action)}
                </AlertDialogAction>
              </AlertDialogFooter>
            </>
          ) : null}
        </AlertDialogContent>
      </AlertDialog>
    </span>
  );
}
