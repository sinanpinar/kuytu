import { SectionNav, type SectionNavItem } from "@/components/admin/section-nav";
import { t } from "@/lib/i18n";

const moneyNav: SectionNavItem[] = [
  { href: "/wallet", label: t("money.walletTitle") },
  { href: "/wallet/buy-coins", label: t("money.buyCoins") },
  { href: "/orders", label: t("money.orders"), match: ["/orders"] },
  { href: "/subscription", label: t("money.subscription") },
];

/** Shared navigation for the wallet, coin purchases, orders and subscription. */
export function MoneyNav() {
  return <SectionNav items={moneyNav} label={t("money.navigation")} />;
}
