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

type Props = {
  planId: number;
  coinPrice: number;
  durationDays: number;
  balance: number;
};

/**
 * Buys a plan from the coin balance. The idempotency key is stable per mount, so a retried
 * click reuses the same ledger entry instead of charging twice. Without enough coins the
 * button is replaced by a pointer to the coin purchase page.
 */
export function SubscribeForm({ planId, coinPrice, durationDays, balance }: Props) {
  const router = useRouter();
  const [idempotencyKey] = useState(() => newIdempotencyKey());
  const [pending, setPending] = useState(false);

  async function subscribe() {
    setPending(true);
    const { data, error, response } = await browserApi.POST("/api/v1/subscriptions", {
      body: { plan_id: planId, idempotency_key: idempotencyKey },
    });

    if (!data) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("money.subscribed"));
    setPending(false);
    router.refresh();
  }

  if (balance < coinPrice) {
    return (
      <div className="flex flex-col gap-2">
        <p className="text-xs text-muted-foreground">{t("money.insufficientCoins")}</p>
        <Link
          href="/wallet/buy-coins"
          className={cn(buttonVariants({ variant: "outline", size: "sm" }), "w-fit")}
        >
          {t("money.buyCoins")}
        </Link>
      </div>
    );
  }

  return (
    <AlertDialog>
      <AlertDialogTrigger
        render={
          <Button size="sm" className="w-fit" disabled={pending}>
            {pending ? t("money.subscribing") : t("money.subscribeWithCoins")}
          </Button>
        }
      />
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{t("money.subscribeConfirmTitle")}</AlertDialogTitle>
          <AlertDialogDescription>
            {formatCoins(coinPrice)} · {durationDays} {t("money.planDays")} ·{" "}
            {t("money.subscribeConfirmCoins")}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>{t("reader.cancel")}</AlertDialogCancel>
          <AlertDialogAction onClick={() => void subscribe()}>
            {t("money.subscribeWithCoins")}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
