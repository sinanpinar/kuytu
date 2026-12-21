"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleCheckIcon, CircleXIcon, ClockIcon } from "lucide-react";
import Link from "next/link";
import { useEffect, useState } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { buttonVariants } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { browserApi } from "@/lib/api/client";
import { formatCoins } from "@/lib/format";
import { t } from "@/lib/i18n";
import { isSettledOrder } from "@/lib/money";
import { cn } from "@/lib/utils";

const POLL_INTERVAL_MS = 2000;
const GIVE_UP_AFTER_MS = 120_000;

/**
 * Polls the order after the provider redirects back. The UI never marks an order paid by
 * itself: the status and the balance always come from the backend.
 */
export function CheckoutStatus({ orderId }: { orderId: number }) {
  const [timedOut, setTimedOut] = useState(false);

  useEffect(() => {
    const timer = window.setTimeout(() => setTimedOut(true), GIVE_UP_AFTER_MS);
    return () => window.clearTimeout(timer);
  }, []);

  const order = useQuery({
    queryKey: ["order", orderId],
    queryFn: async () => {
      const { data } = await browserApi.GET("/api/v1/orders/{order_id}", {
        params: { path: { order_id: orderId } },
      });
      return data ?? null;
    },
    refetchInterval: (query) => {
      const status = query.state.data?.status;
      if (timedOut) return false;
      return status && isSettledOrder(status) ? false : POLL_INTERVAL_MS;
    },
  });

  const status = order.data?.status;
  const paid = status === "paid";
  const note = order.data?.payment_note;
  const review = order.data?.requires_review === true;

  const wallet = useQuery({
    queryKey: ["wallet-balance"],
    enabled: paid,
    queryFn: async () => {
      const { data } = await browserApi.GET("/api/v1/wallet", {
        params: { query: { limit: 1 } },
      });
      return data?.balance ?? null;
    },
  });

  if (order.isPending) {
    return (
      <div className="flex flex-col gap-3">
        <Skeleton className="h-24 w-full" />
        <p className="text-sm text-muted-foreground">{t("money.checking")}</p>
      </div>
    );
  }

  if (!order.data) {
    return (
      <Alert variant="destructive">
        <AlertTitle>{t("errors.NOT_FOUND")}</AlertTitle>
        <AlertDescription>
          <Link href="/orders">{t("money.viewOrders")}</Link>
        </AlertDescription>
      </Alert>
    );
  }

  if (paid) {
    return (
      <div className="flex flex-col gap-4 rounded-xl border border-border p-(--density-inset)">
        <span className="flex items-center gap-2 font-heading text-lg">
          <CircleCheckIcon aria-hidden="true" className="size-5 text-success" />
          {t("money.paidTitle")}
        </span>
        <p className="text-sm text-muted-foreground">{t("money.paidDescription")}</p>
        <dl className="flex flex-wrap gap-6 text-sm">
          <div>
            <dt className="text-xs text-muted-foreground">{t("money.orderNumber")}</dt>
            <dd className="font-mono">#{order.data.id}</dd>
          </div>
          <div>
            <dt className="text-xs text-muted-foreground">{t("money.balance")}</dt>
            <dd className="font-mono">
              {wallet.data === undefined || wallet.data === null ? "—" : formatCoins(wallet.data)}
            </dd>
          </div>
        </dl>
        <div className="flex flex-wrap gap-2">
          <Link href="/wallet" className={cn(buttonVariants({ size: "sm" }))}>
            {t("money.backToWallet")}
          </Link>
          <Link href="/orders" className={cn(buttonVariants({ variant: "outline", size: "sm" }))}>
            {t("money.viewOrders")}
          </Link>
        </div>
      </div>
    );
  }

  if (status === "failed" || status === "cancelled") {
    return (
      <div className="flex flex-col gap-4 rounded-xl border border-border p-(--density-inset)">
        <span className="flex items-center gap-2 font-heading text-lg">
          <CircleXIcon aria-hidden="true" className="size-5 text-destructive" />
          {t("money.failedTitle")}
        </span>
        <p className="text-sm text-muted-foreground">{t("money.failedDescription")}</p>
        {note ? <p className="text-sm">{note}</p> : null}
        <div className="flex flex-wrap gap-2">
          <Link href="/wallet/buy-coins" className={cn(buttonVariants({ size: "sm" }))}>
            {t("money.tryAgain")}
          </Link>
          <Link href="/orders" className={cn(buttonVariants({ variant: "outline", size: "sm" }))}>
            {t("money.viewOrders")}
          </Link>
        </div>
      </div>
    );
  }

  if (status === "expired") {
    return (
      <div className="flex flex-col gap-4 rounded-xl border border-border p-(--density-inset)">
        <span className="flex items-center gap-2 font-heading text-lg">
          <ClockIcon aria-hidden="true" className="size-5 text-muted-foreground" />
          {t("money.expiredTitle")}
        </span>
        <p className="text-sm text-muted-foreground">{t("money.expiredDescription")}</p>
        {note ? <p className="text-sm">{note}</p> : null}
        <div className="flex flex-wrap gap-2">
          <Link href="/wallet/buy-coins" className={cn(buttonVariants({ size: "sm" }))}>
            {t("money.tryAgain")}
          </Link>
          <Link href="/orders" className={cn(buttonVariants({ variant: "outline", size: "sm" }))}>
            {t("money.viewOrders")}
          </Link>
        </div>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-4 rounded-xl border border-border p-(--density-inset)">
      <span className="flex items-center gap-2 font-heading text-lg">
        <ClockIcon aria-hidden="true" className="size-5 text-muted-foreground" />
        {timedOut
          ? t("money.pendingTitle")
          : status === "processing"
            ? t("money.processingTitle")
            : t("money.checking")}
      </span>
      <p className="text-sm text-muted-foreground">
        {timedOut
          ? t("money.pendingDescription")
          : status === "processing"
            ? t("money.processingDescription")
            : t("money.resultTitle")}
      </p>
      {note ? <p className="text-sm">{note}</p> : null}
      {review ? (
        <p className="text-sm text-muted-foreground">{t("money.reviewDescription")}</p>
      ) : null}
      <div className="flex flex-wrap gap-2">
        {order.data.checkout_url ? (
          <a href={order.data.checkout_url} className={cn(buttonVariants({ size: "sm" }))}>
            {t("money.orderContinue")}
          </a>
        ) : null}
        <Link href="/orders" className={cn(buttonVariants({ variant: "outline", size: "sm" }))}>
          {t("money.viewOrders")}
        </Link>
      </div>
    </div>
  );
}
