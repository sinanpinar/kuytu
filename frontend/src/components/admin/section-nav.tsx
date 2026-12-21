"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";

import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

export type SectionNavItem = {
  href: string;
  label: string;
  /** Extra prefixes that should keep this item active. */
  match?: string[];
};

/** Sub-navigation shared by the moderation and admin areas, with the current page marked. */
export function SectionNav({ items, label }: { items: SectionNavItem[]; label: string }) {
  const pathname = usePathname();

  function isActive(item: SectionNavItem) {
    if (pathname === item.href) return true;
    return (item.match ?? []).some(
      (prefix) => pathname === prefix || pathname.startsWith(`${prefix}/`),
    );
  }

  return (
    <nav aria-label={label} className="-mx-1 flex flex-wrap gap-1">
      {items.map((item) => {
        const active = isActive(item);
        return (
          <Link
            key={item.href}
            href={item.href}
            prefetch={false}
            aria-current={active ? "page" : undefined}
            className={cn(
              "rounded-full border px-3 py-1 text-xs transition-colors",
              "focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none",
              active
                ? "border-primary bg-primary text-primary-foreground"
                : "border-border text-muted-foreground hover:bg-muted hover:text-foreground",
            )}
          >
            {item.label}
          </Link>
        );
      })}
    </nav>
  );
}

export const moderationNav: SectionNavItem[] = [
  {
    href: "/moderation",
    label: t("moderation.queueTitle"),
    match: ["/moderation/story", "/moderation/chapter", "/moderation/users"],
  },
  {
    href: "/moderation/reports/content",
    label: t("moderation.contentReports"),
    match: ["/moderation/reports/content"],
  },
  {
    href: "/moderation/reports/copyright",
    label: t("moderation.copyrightReports"),
    match: ["/moderation/reports/copyright"],
  },
  {
    href: "/moderation/reports/error",
    label: t("moderation.errorReports"),
    match: ["/moderation/reports/error"],
  },
  { href: "/moderation/banned-terms", label: t("moderation.bannedTermsTitle") },
];

export const adminNav: SectionNavItem[] = [
  { href: "/admin", label: t("admin.auditTitle") },
  {
    href: "/admin/users",
    label: t("admin.usersTitle"),
    match: ["/admin/users"],
  },
  { href: "/admin/orders", label: t("admin.ordersTitle") },
  {
    href: "/admin/taxonomy",
    label: t("admin.taxonomyTitle"),
    match: ["/admin/taxonomy"],
  },
  { href: "/admin/subscriptions", label: t("admin.subscriptionsTitle") },
  { href: "/admin/plans", label: t("admin.plansTitle") },
  { href: "/admin/ads", label: t("admin.adsTitle") },
  { href: "/admin/payouts", label: t("admin.payoutsTitle") },
  { href: "/admin/automation", label: t("admin.automationTitle") },
  { href: "/admin/integrations", label: t("admin.integrationsTitle") },
  { href: "/admin/settings", label: t("admin.settingsTitle") },
  { href: "/admin/ai-stories", label: t("aiStory.adminTitle") },
];
