"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import {
  EyeOffIcon,
  Loader2Icon,
  RotateCcwIcon,
  SendIcon,
  Trash2Icon,
  Undo2Icon,
} from "lucide-react";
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

type ConfirmCopy = { title: MessagePath; description: MessagePath; action: MessagePath };

const CONFIRM: Record<Action, ConfirmCopy> = {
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
    title: "studio.deleteStoryConfirmTitle",
    description: "studio.deleteStoryConfirmDescription",
    action: "studio.deleteStoryConfirm",
  },
};

const REPUBLISH: ConfirmCopy = {
  title: "studio.republishConfirmTitle",
  description: "studio.republishConfirmDescription",
  action: "studio.republish",
};

const SUCCESS: Record<Action, MessagePath> = {
  submit: "studio.submitted",
  withdraw: "studio.withdrawn",
  unpublish: "studio.unpublished",
  delete: "studio.storyDeleted",
};

const EDITABLE_STATUSES = ["draft", "rejected", "unpublished"];
const DELETABLE_STATUSES = ["draft", "rejected", "unpublished"];

/** One request per author action; returns true when the caller should refresh the page. */
async function performAction(action: Action, storyId: number): Promise<boolean> {
  const params = { path: { story_id: storyId } };
  const result =
    action === "delete"
      ? await browserApi.DELETE("/api/v1/stories/{story_id}", { params })
      : action === "submit"
        ? await browserApi.POST("/api/v1/stories/{story_id}/submit", { params })
        : action === "withdraw"
          ? await browserApi.POST("/api/v1/stories/{story_id}/withdraw", { params })
          : await browserApi.POST("/api/v1/stories/{story_id}/unpublish", { params });

  if (!result.response.ok) {
    toast.error(mutationFailure(result.response, result.error).message);
    return false;
  }

  toast.success(t(SUCCESS[action]));
  return true;
}

/** Story-level transitions from the documented state matrix. */
export function StoryActions({
  storyId,
  status,
  chapterCount,
}: {
  storyId: number;
  status: string;
  chapterCount: number;
}) {
  const router = useRouter();
  const [pendingAction, setPendingAction] = useState<Action | null>(null);
  const [pending, setPending] = useState(false);

  const editable = EDITABLE_STATUSES.includes(status);
  const canSubmit = editable && chapterCount > 0;
  const canWithdraw = status === "pending_review";
  const canUnpublish = status === "published";
  const republishing = status === "unpublished";
  const confirm = pendingAction
    ? pendingAction === "submit" && republishing
      ? REPUBLISH
      : CONFIRM[pendingAction]
    : null;

  async function run(action: Action) {
    setPending(true);
    const ok = await performAction(action, storyId);
    setPending(false);
    setPendingAction(null);
    if (ok) router.refresh();
  }

  return (
    <div className="flex flex-wrap items-center gap-2">
      {canSubmit ? (
        <Button
          size="sm"
          disabled={pending}
          aria-busy={pending && pendingAction === "submit"}
          onClick={() => setPendingAction("submit")}
        >
          {pending && pendingAction === "submit" ? (
            <Loader2Icon aria-hidden="true" className="animate-spin" />
          ) : republishing ? (
            <RotateCcwIcon aria-hidden="true" />
          ) : (
            <SendIcon aria-hidden="true" />
          )}
          {republishing ? t("studio.republish") : t("studio.submitForReview")}
        </Button>
      ) : null}

      {canWithdraw ? (
        <Button
          size="sm"
          variant="outline"
          disabled={pending}
          onClick={() => setPendingAction("withdraw")}
        >
          <Undo2Icon aria-hidden="true" />
          {t("studio.withdraw")}
        </Button>
      ) : null}

      {canUnpublish ? (
        <Button
          size="sm"
          variant="outline"
          disabled={pending}
          onClick={() => setPendingAction("unpublish")}
        >
          <EyeOffIcon aria-hidden="true" />
          {t("studio.unpublishStory")}
        </Button>
      ) : null}

      {editable && !canSubmit ? (
        <span className="text-xs text-muted-foreground">{t("studio.submitHint")}</span>
      ) : null}

      <AlertDialog
        open={pendingAction !== null}
        onOpenChange={(open) => {
          if (!open && !pending) setPendingAction(null);
        }}
      >
        <AlertDialogContent>
          {confirm ? (
            <>
              <AlertDialogHeader>
                <AlertDialogTitle>{t(confirm.title)}</AlertDialogTitle>
                <AlertDialogDescription>{t(confirm.description)}</AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter>
                <AlertDialogCancel disabled={pending}>{t("reader.cancel")}</AlertDialogCancel>
                <AlertDialogAction
                  disabled={pending}
                  onClick={() => pendingAction && void run(pendingAction)}
                >
                  {pending ? (
                    <>
                      <Loader2Icon aria-hidden="true" className="animate-spin" />
                      {t("studio.saving")}
                    </>
                  ) : (
                    t(confirm.action)
                  )}
                </AlertDialogAction>
              </AlertDialogFooter>
            </>
          ) : null}
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

/**
 * Delete lives apart from the day-to-day actions: it is irreversible and only available while
 * the story is hidden. A published story explains why the button is missing instead.
 */
export function StoryDangerZone({ storyId, status }: { storyId: number; status: string }) {
  const router = useRouter();
  const [open, setOpen] = useState(false);
  const [pending, setPending] = useState(false);
  const canDelete = DELETABLE_STATUSES.includes(status);

  async function remove() {
    setPending(true);
    const ok = await performAction("delete", storyId);
    setPending(false);
    setOpen(false);
    if (ok) router.push("/studio");
  }

  return (
    <section
      aria-labelledby="studio-danger-title"
      className="flex flex-col gap-2 rounded-xl border border-destructive/25 bg-destructive/5 p-(--density-inset)"
    >
      <div className="flex items-center gap-2 text-destructive">
        <Trash2Icon aria-hidden="true" className="size-4" />
        <h2 id="studio-danger-title" className="font-heading text-sm font-medium">
          {t("studio.dangerZoneTitle")}
        </h2>
      </div>
      <p className="text-xs text-muted-foreground">
        {canDelete
          ? t("studio.dangerZoneDescription")
          : status === "pending_review"
            ? t("studio.deleteUnavailableInReview")
            : t("studio.deleteUnavailablePublished")}
      </p>
      {canDelete ? (
        <Button
          type="button"
          size="sm"
          variant="destructive"
          className="w-fit"
          disabled={pending}
          onClick={() => setOpen(true)}
        >
          <Trash2Icon aria-hidden="true" />
          {t("studio.deleteStory")}
        </Button>
      ) : null}

      <AlertDialog
        open={open}
        onOpenChange={(next) => {
          if (!next && !pending) setOpen(false);
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t(CONFIRM.delete.title)}</AlertDialogTitle>
            <AlertDialogDescription>{t(CONFIRM.delete.description)}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={pending}>{t("reader.cancel")}</AlertDialogCancel>
            <AlertDialogAction disabled={pending} onClick={() => void remove()}>
              {pending ? (
                <>
                  <Loader2Icon aria-hidden="true" className="animate-spin" />
                  {t("studio.saving")}
                </>
              ) : (
                t(CONFIRM.delete.action)
              )}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </section>
  );
}
