import type { Metadata } from "next";
import Link from "next/link";

import { EmptyState } from "@/components/feedback/empty-state";
import { MoneyShell } from "@/components/money/money-shell";
import { Pager } from "@/components/pagination/pager";
import { Badge } from "@/components/ui/badge";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { StatusBadge } from "@/components/ui/status-badge";
import { getOrders } from "@/lib/api/money";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { formatMoney } from "@/lib/money";
import { orderTypeLabel } from "@/lib/order-type";
import { noIndexMetadata } from "@/lib/seo";
import { parseSkip } from "@/lib/search-params";
import { ORDER_STATUS } from "@/lib/status";

const PAGE_SIZE = 20;

type Props = { searchParams: Promise<{ skip?: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("money.ordersTitle"), t("money.ordersDescription"), "/orders");
}

/**
 * The reader's order history, newest first. The endpoint reports no total, so the page reads one
 * row more than it renders to know whether a next page exists (ADR-139).
 */
export default async function OrdersPage({ searchParams }: Props) {
  await requireUser("/orders");
  const params = await searchParams;
  const skip = parseSkip(params, PAGE_SIZE);

  const token = await readAccessToken();
  const rows = token ? await getOrders(token, { skip, limit: PAGE_SIZE + 1 }) : [];
  const hasNext = rows.length > PAGE_SIZE;
  const orders = rows.slice(0, PAGE_SIZE);

  return (
    <MoneyShell>
      <PageHeader
        title={t("money.ordersTitle")}
        description={t("money.ordersDescription")}
        breadcrumb={[
          { label: t("money.walletTitle"), href: "/wallet" },
          { label: t("money.orders") },
        ]}
      />

      <SectionCard>
        <div className="flex flex-col gap-(--density-gap)">
          {orders.length === 0 ? (
            <EmptyState
              title={t("money.ordersEmpty")}
              description={t("money.ordersEmptyDescription")}
              action={{ label: t("money.buyCoins"), href: "/wallet/buy-coins" }}
            />
          ) : (
            <ul className="divide-y divide-border overflow-hidden rounded-lg border border-border">
              {orders.map((order) => (
                <li key={order.id}>
                  <Link
                    href={`/orders/${order.id}`}
                    className="flex flex-col gap-1 px-(--density-inset) py-(--density-gap) transition-colors hover:bg-muted/50"
                  >
                    <span className="flex flex-wrap items-center justify-between gap-2 text-sm">
                      <span className="flex flex-wrap items-center gap-2">
                        <span className="font-mono text-xs text-muted-foreground">#{order.id}</span>
                        <span>{orderTypeLabel(order.order_type)}</span>
                        <StatusBadge value={order.status} map={ORDER_STATUS} />
                        {order.requires_review ? (
                          <Badge variant="outline">{t("money.orderReview")}</Badge>
                        ) : null}
                      </span>
                      <span className="flex items-center gap-3 text-xs text-muted-foreground">
                        <span>{formatDate(order.created_at)}</span>
                        <span className="font-mono text-sm text-foreground">
                          {formatMoney(order.amount, order.currency)}
                        </span>
                      </span>
                    </span>
                    {order.payment_note ? (
                      <span className="text-xs text-muted-foreground">{order.payment_note}</span>
                    ) : null}
                  </Link>
                </li>
              ))}
            </ul>
          )}

          {skip > 0 || hasNext ? (
            <Pager basePath="/orders" query={{}} skip={skip} limit={PAGE_SIZE} hasNext={hasNext} />
          ) : null}
        </div>
      </SectionCard>
    </MoneyShell>
  );
}
