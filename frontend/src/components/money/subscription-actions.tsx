"use client";

import Link from "next/link";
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
import { Button, buttonVariants } from "@/components/ui/button";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { formatCoins } from "@/lib/format";
import { t } from "@/lib/i18n";
import { newIdempotencyKey } from "@/lib/money";
import { cn } from "@/lib/utils";

/**
 * Renew and cancel for the current subscription; both re-read the state from the server.
 * Renewal is another coin purchase: the button shows the plan price and stays disabled when
 * the balance is short.
 */
export function SubscriptionActions({
  subscriptionId,
  coinPrice,
  balance,
}: {
  subscriptionId: number;
  coinPrice: number;
  balance: number;
}) {
  const router = useRouter();
  const [idempotencyKey] = useState(() => newIdempotencyKey());
  const [pending, setPending] = useState(false);

  const affordable = balance >= coinPrice;

  async function renew() {
    setPending(true);
    const { data, error, response } = await browserApi.POST("/api/v1/subscriptions/me/renew", {
      body: { idempotency_key: idempotencyKey },
    });

    if (!data) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("money.renewed"));
    setPending(false);
    router.refresh();
  }

  async function cancel() {
    setPending(true);
    const { error, response } = await browserApi.PATCH(
      "/api/v1/subscriptions/{subscription_id}/cancel",
      { params: { path: { subscription_id: subscriptionId } } },
    );

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("money.cancelDone"));
    setPending(false);
    router.refresh();
  }

  return (
    <div className="flex flex-wrap items-center gap-2">
      {coinPrice > 0 ? (
        <Button size="sm" disabled={pending || !affordable} onClick={() => void renew()}>
          {t("money.renewWithCoins")} · {formatCoins(coinPrice)}
        </Button>
      ) : null}
      {coinPrice > 0 && !affordable ? (
        <Link
          href="/wallet/buy-coins"
          className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
        >
          {t("money.buyCoins")}
        </Link>
      ) : null}

      <AlertDialog>
        <AlertDialogTrigger
          render={
            <Button size="sm" variant="destructive" disabled={pending}>
              {t("money.cancelSubscription")}
            </Button>
          }
        />
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("money.cancelConfirmTitle")}</AlertDialogTitle>
            <AlertDialogDescription>{t("money.cancelConfirmDescription")}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t("reader.cancel")}</AlertDialogCancel>
            <AlertDialogAction onClick={() => void cancel()}>
              {t("money.cancelSubscription")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
