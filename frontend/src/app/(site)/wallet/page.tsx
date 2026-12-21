import { CreditCardIcon, ReceiptTextIcon, SparklesIcon } from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";

import { EmptyState } from "@/components/feedback/empty-state";
import { MoneyShell } from "@/components/money/money-shell";
import { Pager } from "@/components/pagination/pager";
import { Badge } from "@/components/ui/badge";
import { buttonVariants } from "@/components/ui/button";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { StatusBadge } from "@/components/ui/status-badge";
import { getWallet } from "@/lib/api/money";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { formatCoins, formatDate, formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";
import { parseSkip } from "@/lib/search-params";
import { COIN_TRANSACTION } from "@/lib/status";
import { cn } from "@/lib/utils";

const PAGE_SIZE = 20;

type Props = { searchParams: Promise<{ skip?: string; limit?: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("money.walletTitle"), t("money.walletDescription"), "/wallet");
}

/** Wallet: the balance and the ledger, both straight from the backend. */
export default async function WalletPage({ searchParams }: Props) {
  await requireUser("/wallet");
  const params = await searchParams;
  const skip = parseSkip(params, PAGE_SIZE);
  const token = await readAccessToken();
  const wallet = token ? await getWallet(token, skip, PAGE_SIZE) : null;

  const transactions = wallet?.transactions ?? [];
  const hasNext = Boolean(wallet && wallet.total > skip + transactions.length);

  return (
    <MoneyShell>
      <PageHeader
        title={t("money.walletTitle")}
        description={t("money.walletDescription")}
        actions={
          <Link href="/wallet/buy-coins" className={cn(buttonVariants())}>
            <SparklesIcon aria-hidden="true" />
            {t("money.buyCoins")}
          </Link>
        }
      />

      <SectionCard title={t("money.balance")}>
        <div className="flex flex-col gap-(--density-stack)">
          <span className="font-heading text-4xl tracking-tight tabular-nums">
            {formatCoins(wallet?.balance ?? 0)}
          </span>
          <div className="flex flex-wrap gap-2">
            <Link href="/orders" className={cn(buttonVariants({ variant: "outline", size: "sm" }))}>
              <ReceiptTextIcon aria-hidden="true" />
              {t("money.orders")}
            </Link>
            <Link
              href="/subscription"
              className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
            >
              <CreditCardIcon aria-hidden="true" />
              {t("money.subscription")}
            </Link>
          </div>
        </div>
      </SectionCard>

      <SectionCard
        title={t("money.transactionsTitle")}
        action={
          wallet ? <Badge variant="secondary">{formatNumber(wallet.total)}</Badge> : undefined
        }
      >
        <div className="flex flex-col gap-(--density-gap)">
          {transactions.length === 0 ? (
            <EmptyState
              title={t("money.transactionsEmpty")}
              description={t("money.transactionsEmptyDescription")}
            />
          ) : (
            <ul className="divide-y divide-border overflow-hidden rounded-lg border border-border">
              {transactions.map((entry) => (
                <li
                  key={entry.id}
                  className="flex flex-wrap items-center justify-between gap-2 px-(--density-inset) py-(--density-gap)"
                >
                  <span className="flex flex-wrap items-center gap-2 text-sm">
                    <StatusBadge value={entry.type} map={COIN_TRANSACTION} />
                    <span
                      className={cn(
                        "font-mono tabular-nums",
                        entry.amount >= 0 ? "text-success" : "text-foreground",
                      )}
                    >
                      {formatCoins(entry.amount)}
                    </span>
                  </span>
                  <span className="flex items-center gap-3 text-xs text-muted-foreground">
                    <span>{formatDate(entry.created_at)}</span>
                    <span className="font-mono tabular-nums">
                      {formatCoins(entry.balance_after)}
                    </span>
                  </span>
                </li>
              ))}
            </ul>
          )}

          {transactions.length > 0 ? (
            <Pager basePath="/wallet" query={{}} skip={skip} limit={PAGE_SIZE} hasNext={hasNext} />
          ) : null}
        </div>
      </SectionCard>
    </MoneyShell>
  );
}
