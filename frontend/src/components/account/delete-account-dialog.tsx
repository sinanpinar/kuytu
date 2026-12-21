"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { FieldMessage } from "@/components/forms/field-message";
import { FormFailure } from "@/components/forms/form-failure";
import { PasswordInput } from "@/components/forms/password-input";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useCountdown } from "@/hooks/use-countdown";
import { deleteAccount, type AuthFailure } from "@/lib/auth/client";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";

import { exportMyData } from "./export-data-button";

/**
 * Close the account (ADR-030).
 *
 * Two guards, both required by the backend: the current password and the literal word `delete`.
 * The copy states the two consequences that cannot be undone — every device is signed out now,
 * and the coins left on the account stay there: they are not spent, not refunded and not
 * transferred anywhere.
 */
export function DeleteAccountDialog({ coinBalance }: { coinBalance: number }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const countdown = useCountdown();
  const [open, setOpen] = useState(false);
  const [password, setPassword] = useState("");
  const [confirmWord, setConfirmWord] = useState("");
  const [failure, setFailure] = useState<AuthFailure | null>(null);
  const [pending, setPending] = useState(false);
  const [graceEndsAt, setGraceEndsAt] = useState<string | null>(null);

  const ready = password.length > 0 && confirmWord.trim().toLowerCase() === "delete";

  async function onSubmit() {
    setFailure(null);
    setPending(true);
    try {
      const result = await deleteAccount({ password, confirm: confirmWord });
      if (!result.ok) {
        countdown.start(result.retryAfter);
        setFailure(result);
        return;
      }

      setGraceEndsAt(result.data.grace_ends_at);
      // The session is dead server-side; drop the client cache so nothing personal survives.
      queryClient.clear();
      toast.success(t("account.deleteDone"));
      router.push("/");
      router.refresh();
    } finally {
      setPending(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger
        render={
          <Button variant="destructive" size="sm">
            {t("account.deleteAction")}
          </Button>
        }
      />
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t("account.deleteTitle")}</DialogTitle>
          <DialogDescription>{t("account.deleteWarning")}</DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-(--density-stack)">
          <p className="rounded-lg border border-destructive/40 bg-destructive/5 p-3 text-sm">
            {t("account.dangerBalanceNote")}
          </p>
          {coinBalance > 0 ? (
            <p className="text-sm font-medium">
              {t("account.deleteBalance").replace("{coins}", String(coinBalance))}
            </p>
          ) : null}
          {graceEndsAt ? (
            <p className="text-sm">
              {t("account.deleteGrace").replace("{date}", formatDate(graceEndsAt))}
            </p>
          ) : null}

          <div className="flex flex-col gap-1">
            <Label htmlFor="delete-password">{t("account.currentPassword")}</Label>
            <PasswordInput
              id="delete-password"
              autoComplete="current-password"
              value={password}
              onChange={(event) => setPassword(event.target.value)}
            />
          </div>

          <div className="flex flex-col gap-1">
            <Label htmlFor="delete-confirm">{t("account.deleteConfirmLabel")}</Label>
            <Input
              id="delete-confirm"
              autoComplete="off"
              value={confirmWord}
              onChange={(event) => setConfirmWord(event.target.value)}
            />
            <FieldMessage message={t("account.deleteConfirmHint")} />
          </div>

          {failure ? <FormFailure failure={failure} countdown={countdown} /> : null}

          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="destructive"
              size="sm"
              disabled={!ready || pending || countdown.active}
              onClick={onSubmit}
            >
              {t("account.deleteSubmit")}
            </Button>
            <Button variant="ghost" size="sm" onClick={() => setOpen(false)}>
              {t("account.cancel")}
            </Button>
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                void exportMyData(t("account.exportFailed"));
              }}
            >
              {t("account.exportAction")}
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
