import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { connection } from "next/server";

import { MockCheckoutActions } from "@/components/money/mock-checkout-actions";
import { getOrder } from "@/lib/api/money";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { mockPaymentsEnabled } from "@/lib/env";
import { t } from "@/lib/i18n";
import { formatMoney } from "@/lib/money";
import { noIndexMetadata } from "@/lib/seo";

type Props = {
  params: Promise<{ reference: string }>;
  searchParams: Promise<{ order_id?: string }>;
};

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("money.mockTitle"), t("money.mockNote"), "/checkout/mock");
}

/**
 * Stand-in for the provider's hosted checkout page. It only exists when `DEV_PAYMENTS=1`, and
 * it finishes an order by posting a *signed* webhook through the BFF (never by touching the
 * order itself).
 */
export default async function MockCheckoutPage({ params, searchParams }: Props) {
  // Request-time first: a flag read during prerendering would bake the 404 into the shell.
  await connection();
  if (!mockPaymentsEnabled) notFound();

  const { reference } = await params;
  const { order_id } = await searchParams;
  const orderId = Number.parseInt(order_id ?? "", 10);
  if (!Number.isFinite(orderId) || orderId <= 0) notFound();

  await requireUser(`/checkout/mock/${reference}?order_id=${orderId}`);
  const token = await readAccessToken();
  const order = token ? await getOrder(token, orderId) : null;
  if (!order) notFound();

  return (
    <div className="mx-auto flex w-full max-w-xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6">
      <header className="flex flex-col gap-2">
        <span className="w-fit rounded-full border border-border px-2 py-0.5 text-[10px] text-muted-foreground">
          {t("money.mockTitle")}
        </span>
        <h1 className="font-heading text-2xl font-semibold tracking-tight">
          {t("money.orderTitle")} #{order.id}
        </h1>
        <p className="text-sm text-muted-foreground">{t("money.mockNote")}</p>
      </header>

      <dl className="flex flex-wrap gap-8 rounded-xl border border-border p-(--density-inset)">
        <div>
          <dt className="text-xs text-muted-foreground">{t("money.mockAmount")}</dt>
          <dd className="font-heading text-xl">{formatMoney(order.amount, order.currency)}</dd>
        </div>
        {order.coins ? (
          <div>
            <dt className="text-xs text-muted-foreground">{t("money.orderCoins")}</dt>
            <dd className="font-mono text-lg">{order.coins}</dd>
          </div>
        ) : null}
        <div>
          <dt className="text-xs text-muted-foreground">{t("money.orderStatus")}</dt>
          <dd className="text-sm">{order.status}</dd>
        </div>
      </dl>

      <MockCheckoutActions orderId={order.id} />

      <Link href="/orders" className="text-xs text-muted-foreground hover:text-foreground">
        ← {t("money.viewOrders")}
      </Link>
    </div>
  );
}
