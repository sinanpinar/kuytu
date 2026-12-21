import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { TriangleAlertIcon } from "lucide-react";

import { MoneyShell } from "@/components/money/money-shell";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { buttonVariants } from "@/components/ui/button";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { StatusBadge } from "@/components/ui/status-badge";
import { getOrder } from "@/lib/api/money";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { formatMoney, isPendingOrder } from "@/lib/money";
import { orderTypeLabel } from "@/lib/order-type";
import { noIndexMetadata } from "@/lib/seo";
import { ORDER_STATUS } from "@/lib/status";
import { cn } from "@/lib/utils";

type Props = { params: Promise<{ orderId: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("money.orderTitle"), t("money.ordersDescription"), "/orders");
}

function parseId(raw: string): number | null {
  const value = Number.parseInt(raw, 10);
  return Number.isFinite(value) && value > 0 ? value : null;
}

export default async function OrderDetailPage({ params }: Props) {
  const { orderId } = await params;
  const id = parseId(orderId);
  if (!id) notFound();

  await requireUser(`/orders/${id}`);
  const token = await readAccessToken();
  const order = token ? await getOrder(token, id) : null;
  if (!order) notFound();

  return (
    <MoneyShell>
      <PageHeader
        title={`${t("money.orderTitle")} #${order.id}`}
        breadcrumb={[
          { label: t("money.walletTitle"), href: "/wallet" },
          { label: t("money.orders"), href: "/orders" },
          { label: `#${order.id}` },
        ]}
        actions={
          <StatusBadge value={order.status} map={ORDER_STATUS} className="h-6 px-3 text-sm" />
        }
      />

      <SectionCard title={t("money.orderSummary")}>
        <dl className="grid gap-(--density-gap) sm:grid-cols-2">
          <div>
            <dt className="text-xs text-muted-foreground">{t("money.orderType")}</dt>
            <dd className="text-sm">{orderTypeLabel(order.order_type)}</dd>
          </div>
          <div>
            <dt className="text-xs text-muted-foreground">{t("money.orderAmount")}</dt>
            <dd className="font-mono text-sm">{formatMoney(order.amount, order.currency)}</dd>
          </div>
          {order.coins ? (
            <div>
              <dt className="text-xs text-muted-foreground">{t("money.orderCoins")}</dt>
              <dd className="font-mono text-sm">{order.coins}</dd>
            </div>
          ) : null}
          {order.plan_id ? (
            <div>
              <dt className="text-xs text-muted-foreground">{t("money.orderPlan")}</dt>
              <dd className="font-mono text-sm">#{order.plan_id}</dd>
            </div>
          ) : null}
          <div>
            <dt className="text-xs text-muted-foreground">{t("money.orderProvider")}</dt>
            <dd className="text-sm">{order.provider}</dd>
          </div>
          <div>
            <dt className="text-xs text-muted-foreground">{t("money.orderCreated")}</dt>
            <dd className="text-sm">{formatDate(order.created_at)}</dd>
          </div>
          {order.paid_at ? (
            <div>
              <dt className="text-xs text-muted-foreground">{t("money.orderPaidAt")}</dt>
              <dd className="text-sm">{formatDate(order.paid_at)}</dd>
            </div>
          ) : null}
          {order.provider_status ? (
            <div>
              <dt className="text-xs text-muted-foreground">{t("money.orderProviderStatus")}</dt>
              <dd className="text-sm">{order.provider_status}</dd>
            </div>
          ) : null}
          {order.paid_amount ? (
            <div>
              <dt className="text-xs text-muted-foreground">{t("money.orderPaidAmount")}</dt>
              <dd className="font-mono text-sm">
                {formatMoney(order.paid_amount, order.paid_currency ?? order.currency)}
              </dd>
            </div>
          ) : null}
        </dl>
      </SectionCard>

      {order.payment_note ? (
        <SectionCard title={t("money.orderNote")}>
          <p className="text-sm text-muted-foreground">{order.payment_note}</p>
        </SectionCard>
      ) : null}

      {order.manual_refund_required ? (
        <Alert variant="destructive">
          <TriangleAlertIcon aria-hidden="true" />
          <AlertTitle>{t("money.orderManualRefund")}</AlertTitle>
          <AlertDescription>{t("money.orderManualRefundDescription")}</AlertDescription>
        </Alert>
      ) : null}

      {isPendingOrder(order.status) ? (
        <div className="flex flex-wrap gap-2">
          <a href={order.checkout_url ?? "#"} className={cn(buttonVariants({ size: "sm" }))}>
            {t("money.orderContinue")}
          </a>
          <Link
            href={`/checkout/result?order_id=${order.id}`}
            className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
          >
            {t("money.resultTitle")}
          </Link>
        </div>
      ) : (
        <Link
          href="/wallet"
          className={cn(buttonVariants({ variant: "outline", size: "sm" }), "w-fit")}
        >
          {t("money.backToWallet")}
        </Link>
      )}
    </MoneyShell>
  );
}
