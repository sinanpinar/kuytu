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
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { formatDate } from "@/lib/format";
import { t, type MessagePath } from "@/lib/i18n";

type Action = "ban" | "suspend" | "shadow-ban" | "unban";

const CONFIRM: Record<
  Exclude<Action, "unban">,
  { title: MessagePath; description: MessagePath }
> = {
  ban: {
    title: "moderation.sanctionConfirm.banTitle",
    description: "moderation.sanctionConfirm.banDescription",
  },
  suspend: {
    title: "moderation.sanctionConfirm.suspendTitle",
    description: "moderation.sanctionConfirm.suspendDescription",
  },
  "shadow-ban": {
    title: "moderation.sanctionConfirm.shadowBanTitle",
    description: "moderation.sanctionConfirm.shadowBanDescription",
  },
};

const ACTION_LABEL: Record<Action, MessagePath> = {
  ban: "moderation.ban",
  suspend: "moderation.suspend",
  "shadow-ban": "moderation.shadowBan",
  unban: "moderation.unban",
};

/**
 * Sanctions for one user. Ban / shadow-ban / suspend require a reason and go through a
 * confirmation dialog whose button carries the action's own name; unban needs no reason and no
 * dialog. The toast names the outcome the server answered with (ADR-141).
 */
export function SanctionForm({ userId }: { userId: number }) {
  const router = useRouter();
  const [reason, setReason] = useState("");
  const [until, setUntil] = useState("");
  const [pending, setPending] = useState<Action | null>(null);

  async function run(action: Action) {
    setPending(action);
    const trimmed = reason.trim();

    const result =
      action === "ban"
        ? await browserApi.POST("/api/v1/admin/users/{user_id}/ban", {
            params: { path: { user_id: userId } },
            body: { reason: trimmed },
          })
        : action === "suspend"
          ? await browserApi.POST("/api/v1/admin/users/{user_id}/suspend", {
              params: { path: { user_id: userId } },
              body: { reason: trimmed, until: new Date(until).toISOString() },
            })
          : action === "shadow-ban"
            ? await browserApi.POST("/api/v1/admin/users/{user_id}/shadow-ban", {
                params: { path: { user_id: userId } },
                body: { reason: trimmed },
              })
            : await browserApi.POST("/api/v1/admin/users/{user_id}/unban", {
                params: { path: { user_id: userId } },
              });

    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      setPending(null);
      return;
    }

    const sanction = result.data;
    toast.success(
      action === "suspend"
        ? t("moderation.sanctioned.suspended", {
            date: sanction?.suspended_until
              ? formatDate(sanction.suspended_until)
              : formatDate(until),
          })
        : action === "ban"
          ? t("moderation.sanctioned.banned")
          : action === "shadow-ban"
            ? t("moderation.sanctioned.shadowBanned")
            : t("moderation.sanctioned.unbanned"),
    );
    setPending(null);
    setReason("");
    setUntil("");
    router.refresh();
  }

  const missingReason = reason.trim().length === 0;
  const missingUntil = until.length === 0;
  const disabledFor = (action: Action) =>
    pending !== null ||
    (action !== "unban" && missingReason) ||
    (action === "suspend" && missingUntil);

  return (
    <div className="flex flex-col gap-3">
      <div className="grid gap-3 sm:grid-cols-2">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="sanction-reason">{t("moderation.reason")}</Label>
          <Input
            id="sanction-reason"
            value={reason}
            onChange={(event) => setReason(event.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="sanction-until">{t("moderation.suspendUntil")}</Label>
          <Input
            id="sanction-until"
            type="datetime-local"
            value={until}
            aria-describedby="sanction-until-hint"
            onChange={(event) => setUntil(event.target.value)}
          />
          <span id="sanction-until-hint" className="text-xs text-muted-foreground">
            {t("moderation.suspendHint")}
          </span>
        </div>
      </div>

      <div className="flex flex-wrap gap-2">
        {(["ban", "suspend", "shadow-ban"] as const).map((action) => (
          <AlertDialog key={action}>
            <AlertDialogTrigger
              render={
                <Button size="sm" variant="destructive" disabled={disabledFor(action)}>
                  {t(ACTION_LABEL[action])}
                </Button>
              }
            />
            <AlertDialogContent>
              <AlertDialogHeader>
                <AlertDialogTitle>{t(CONFIRM[action].title)}</AlertDialogTitle>
                <AlertDialogDescription>{t(CONFIRM[action].description)}</AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter>
                <AlertDialogCancel>{t("reader.cancel")}</AlertDialogCancel>
                <AlertDialogAction disabled={pending === action} onClick={() => void run(action)}>
                  {t(ACTION_LABEL[action])}
                </AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>
        ))}
        <Button
          size="sm"
          variant="outline"
          disabled={pending !== null}
          onClick={() => void run("unban")}
        >
          {t("moderation.unban")}
        </Button>
      </div>
    </div>
  );
}
