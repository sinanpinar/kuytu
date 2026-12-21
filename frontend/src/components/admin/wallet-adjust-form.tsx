"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";

/** Signed coin adjustment for one wallet; the reason is required by the backend. */
export function WalletAdjustForm({ userId }: { userId: number }) {
  const router = useRouter();
  const [amount, setAmount] = useState("");
  const [reason, setReason] = useState("");
  const [pending, setPending] = useState(false);

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();

    const coins = Number.parseInt(amount, 10);
    if (!Number.isFinite(coins) || coins === 0) {
      toast.error(t("errors.VALIDATION_ERROR"));
      return;
    }

    setPending(true);
    const { error, response } = await browserApi.POST("/api/v1/admin/wallets/{user_id}/adjust", {
      params: { path: { user_id: userId } },
      body: { amount: coins, reason: reason.trim() },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("admin.adjusted"));
    setAmount("");
    setReason("");
    setPending(false);
    router.refresh();
  }

  return (
    <form onSubmit={submit} className="flex flex-wrap items-end gap-3">
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="wallet-amount">{t("admin.amount")}</Label>
        <Input
          id="wallet-amount"
          inputMode="numeric"
          className="w-32"
          value={amount}
          onChange={(event) => setAmount(event.target.value)}
          required
        />
      </div>
      <div className="flex min-w-48 flex-1 flex-col gap-1.5">
        <Label htmlFor="wallet-reason">{t("admin.reason")}</Label>
        <Input
          id="wallet-reason"
          value={reason}
          onChange={(event) => setReason(event.target.value)}
          required
        />
      </div>
      <Button type="submit" size="sm" disabled={pending}>
        {t("admin.adjust")}
      </Button>
    </form>
  );
}

/** Releases every due earning (pending → available) and credits author wallets. */
export function ReleaseEarningsButton() {
  const router = useRouter();
  const [pending, setPending] = useState(false);

  async function release() {
    setPending(true);
    const { error, response } = await browserApi.POST("/api/v1/admin/earnings/release");

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("admin.releaseDone"));
    setPending(false);
    router.refresh();
  }

  return (
    <Button size="sm" disabled={pending} onClick={() => void release()}>
      {t("admin.release")}
    </Button>
  );
}
