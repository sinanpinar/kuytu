import type { Metadata } from "next";
import Link from "next/link";

import { MoneyShell } from "@/components/money/money-shell";
import { PlanList } from "@/components/money/plan-list";
import { SubscriptionActions } from "@/components/money/subscription-actions";
import { SubscriptionPeriod } from "@/components/money/subscription-period";
import { buttonVariants } from "@/components/ui/button";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { StatusBadge } from "@/components/ui/status-badge";
import { getMySubscription, getPlans, getWallet } from "@/lib/api/money";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { formatCoins, formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";
import { SUBSCRIPTION_STATUS } from "@/lib/status";
import { cn } from "@/lib/utils";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("money.subscriptionTitle"),
    t("money.subscriptionDescription"),
    "/subscription",
  );
}

export default async function SubscriptionPage() {
  await requireUser("/subscription");
  const token = await readAccessToken();
  const [plans, subscription, wallet] = await Promise.all([
    getPlans(),
    token ? getMySubscription(token) : Promise.resolve(null),
    token ? getWallet(token, 0, 1) : Promise.resolve(null),
  ]);

  const balance = wallet?.balance ?? 0;
  const active = subscription?.status === "active" || subscription?.status === "past_due";

  return (
    <MoneyShell>
      <PageHeader
        title={t("money.subscriptionTitle")}
        description={t("money.subscriptionDescription")}
        actions={
          <Link href="/wallet" className={cn(buttonVariants({ variant: "outline", size: "sm" }))}>
            {t("money.walletTitle")}
          </Link>
        }
      />

      <p className="text-xs text-muted-foreground">
        <Link href="/refunds" className="text-primary underline underline-offset-4">
          {t("legal.pages.refunds.label")}
        </Link>
        {" — "}
        {t("legal.beforeYouPayHint")}
      </p>

      <SectionCard title={t("money.currentTitle")}>
        {subscription ? (
          <div className="flex flex-col gap-(--density-stack)">
            <div className="flex flex-wrap items-center gap-3 text-sm">
              <StatusBadge value={subscription.status} map={SUBSCRIPTION_STATUS} />
              {subscription.plan ? <span>{subscription.plan.name}</span> : null}
              <span className="text-xs text-muted-foreground">
                {t("money.periodEnds")}: {formatDate(subscription.current_period_end)}
              </span>
              {subscription.cancel_at_period_end ? (
                <span className="text-xs text-muted-foreground">
                  {t("money.cancelAtPeriodEnd")}
                </span>
              ) : null}
              {!subscription.auto_renew ? (
                <span className="text-xs text-muted-foreground">{t("money.manualRenewal")}</span>
              ) : null}
            </div>
            {active ? (
              <SubscriptionPeriod
                start={subscription.current_period_start}
                end={subscription.current_period_end}
              />
            ) : null}
            {active && !subscription.cancel_at_period_end ? (
              <SubscriptionActions
                subscriptionId={subscription.id}
                coinPrice={subscription.plan?.price ?? 0}
                balance={balance}
              />
            ) : null}
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">{t("money.noSubscription")}</p>
        )}
      </SectionCard>

      <SectionCard title={t("money.balance")}>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <span className="font-heading text-3xl tracking-tight tabular-nums">
            {formatCoins(balance)}
          </span>
          <div className="flex flex-wrap gap-2">
            <Link href="/wallet/buy-coins" className={cn(buttonVariants({ size: "sm" }))}>
              {t("money.buyCoins")}
            </Link>
            <Link href="/wallet" className={cn(buttonVariants({ variant: "outline", size: "sm" }))}>
              {t("money.walletTitle")}
            </Link>
          </div>
        </div>
      </SectionCard>

      <SectionCard title={t("money.plansTitle")}>
        <PlanList plans={plans} balance={balance} />
      </SectionCard>
    </MoneyShell>
  );
}
