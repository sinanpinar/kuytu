import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { CheckoutStatus } from "@/components/money/checkout-status";
import { MoneyShell } from "@/components/money/money-shell";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { requireUser } from "@/lib/auth/require-user";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

type Props = { searchParams: Promise<{ order_id?: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("money.resultTitle"), t("money.ordersDescription"), "/checkout/result");
}

/** Return page after the provider: the polling island owns the whole state machine. */
export default async function CheckoutResultPage({ searchParams }: Props) {
  const { order_id } = await searchParams;
  const orderId = Number.parseInt(order_id ?? "", 10);
  if (!Number.isFinite(orderId) || orderId <= 0) notFound();

  await requireUser(`/checkout/result?order_id=${orderId}`);

  return (
    <MoneyShell>
      <PageHeader
        title={t("money.resultTitle")}
        description={`${t("money.orderNumber")} #${orderId}`}
        breadcrumb={[
          { label: t("money.walletTitle"), href: "/wallet" },
          { label: t("money.orders"), href: "/orders" },
          { label: t("money.resultTitle") },
        ]}
      />

      <SectionCard>
        <CheckoutStatus orderId={orderId} />
      </SectionCard>
    </MoneyShell>
  );
}
