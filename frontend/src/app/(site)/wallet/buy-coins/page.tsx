import type { Metadata } from "next";
import Link from "next/link";

import { BuyCoinsForm } from "@/components/money/buy-coins-form";
import { MoneyShell } from "@/components/money/money-shell";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { requireUser } from "@/lib/auth/require-user";
import { getPaymentProviders } from "@/lib/api/money";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("money.buyTitle"), t("money.buyDescription"), "/wallet/buy-coins");
}

export default async function BuyCoinsPage() {
  await requireUser("/wallet/buy-coins");
  const providers = await getPaymentProviders();

  return (
    <MoneyShell>
      <PageHeader
        title={t("money.buyTitle")}
        description={t("money.buyDescription")}
        breadcrumb={[
          { label: t("money.walletTitle"), href: "/wallet" },
          { label: t("money.buyCoins") },
        ]}
      />

      <p className="text-xs text-muted-foreground">
        <Link href="/refunds" className="text-primary underline underline-offset-4">
          {t("legal.pages.refunds.label")}
        </Link>
        {" — "}
        {t("legal.beforeYouPayHint")}
      </p>

      <SectionCard>
        <BuyCoinsForm providers={providers} />
      </SectionCard>
    </MoneyShell>
  );
}
