import type { Metadata } from "next";

import { PayoutForm } from "@/components/studio/payout-form";
import { EmptyState } from "@/components/feedback/empty-state";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { StatGrid } from "@/components/ui/stat";
import { StatusBadge } from "@/components/ui/status-badge";
import { getEarnings, getPayoutRequests } from "@/lib/api/studio";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { formatCoins, formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";
import { EARNING_STATUS, PAYOUT_STATUS } from "@/lib/status";

const EARNING_SOURCE_LABELS = {
  unlock: "studio.earningSources.unlock",
  tip: "studio.earningSources.tip",
  subscription_revenue_share: "studio.earningSources.subscription",
} as const;

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("studio.earningsTitle"),
    t("studio.earningsDescription"),
    "/studio/earnings",
  );
}

function total(value: number | undefined): string {
  return formatCoins(value ?? 0);
}

export default async function EarningsPage() {
  await requireUser("/studio/earnings");
  const token = await readAccessToken();
  const [earnings, requests] = await Promise.all([
    token ? getEarnings(token) : Promise.resolve(null),
    token ? getPayoutRequests(token) : Promise.resolve([]),
  ]);

  const hasPending = requests.some((request) => request.status === "pending");

  return (
    <div className="flex w-full flex-col gap-(--density-section)">
      <PageHeader title={t("studio.earningsTitle")} description={t("studio.earningsDescription")} />

      {earnings ? (
        <StatGrid
          items={[
            { label: t("studio.pendingLabel"), value: total(earnings.pending) },
            { label: t("studio.availableLabel"), value: total(earnings.available) },
            { label: t("studio.paidOutLabel"), value: total(earnings.paid_out) },
            { label: t("studio.walletLabel"), value: total(earnings.wallet_balance) },
          ]}
        />
      ) : (
        <p className="text-sm text-muted-foreground">{t("errors.CLIENT_NETWORK")}</p>
      )}

      <SectionCard title={t("studio.ledgerTitle")}>
        {earnings && earnings.earnings.length > 0 ? (
          <ul className="divide-y divide-border overflow-hidden rounded-lg border border-border">
            {earnings.earnings.map((entry) => (
              <li
                key={entry.id}
                className="flex flex-wrap items-center justify-between gap-2 px-(--density-inset) py-(--density-gap)"
              >
                <span className="flex flex-wrap items-center gap-2 text-sm">
                  <StatusBadge value={entry.status} map={EARNING_STATUS} />
                  <span className="text-muted-foreground">
                    {EARNING_SOURCE_LABELS[entry.source as keyof typeof EARNING_SOURCE_LABELS]
                      ? t(EARNING_SOURCE_LABELS[entry.source as keyof typeof EARNING_SOURCE_LABELS])
                      : entry.source}
                  </span>
                </span>
                <span className="flex items-center gap-3 text-xs text-muted-foreground">
                  <span>{formatDate(entry.created_at)}</span>
                  <span className="font-mono text-sm text-foreground">
                    {formatCoins(entry.amount)}
                  </span>
                </span>
              </li>
            ))}
          </ul>
        ) : (
          <EmptyState
            title={t("studio.ledgerEmpty")}
            description={t("studio.ledgerEmptyDescription")}
          />
        )}
      </SectionCard>

      <SectionCard title={t("studio.payoutTitle")}>
        <PayoutForm
          available={earnings?.available ?? 0}
          minimum={earnings?.minimum_payout_coins ?? 0}
          hasPending={hasPending}
        />
      </SectionCard>

      <SectionCard title={t("studio.requestsTitle")}>
        {requests.length === 0 ? (
          <EmptyState
            title={t("studio.requestsEmpty")}
            description={t("studio.requestsEmptyDescription")}
          />
        ) : (
          <ul className="divide-y divide-border overflow-hidden rounded-lg border border-border">
            {requests.map((request) => (
              <li
                key={request.id}
                className="flex flex-wrap items-center justify-between gap-2 px-(--density-inset) py-(--density-gap)"
              >
                <span className="flex items-center gap-2 text-sm">
                  <StatusBadge value={request.status} map={PAYOUT_STATUS} />
                  <span className="font-mono">{formatCoins(request.amount)}</span>
                  <span className="text-xs text-muted-foreground">{request.payment_method}</span>
                </span>
                <span className="text-xs text-muted-foreground">
                  {formatDate(request.created_at)}
                </span>
              </li>
            ))}
          </ul>
        )}
      </SectionCard>
    </div>
  );
}
