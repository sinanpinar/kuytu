import type { ReactNode } from "react";

import { SectionNav, type SectionNavItem } from "@/components/admin/section-nav";
import { requireUser } from "@/lib/auth/require-user";
import { t } from "@/lib/i18n";

const accountNav: SectionNavItem[] = [
  { href: "/account", label: t("account.overviewTitle") },
  { href: "/account/settings", label: t("account.settingsTitle") },
  { href: "/account/library", label: t("library.title") },
  { href: "/account/notifications", label: t("notifications.title") },
  { href: "/account/blocked", label: t("blocked.title") },
];

/** One guard and one sub-navigation for every account page. */
export default async function AccountLayout({ children }: { children: ReactNode }) {
  await requireUser("/account");

  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6">
      <SectionNav items={accountNav} label={t("account.navigation")} />
      {children}
    </div>
  );
}
