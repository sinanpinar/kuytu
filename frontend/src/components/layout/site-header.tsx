import { SearchIcon } from "lucide-react";
import Link from "next/link";

import { AccountMenu } from "@/components/layout/account-menu";
import { HeaderSearch } from "@/components/layout/header-search";
import { NavLink } from "@/components/layout/nav-link";
import { NotificationBell } from "@/components/layout/notification-bell";
import { primaryNavItems } from "@/components/layout/nav-items";
import { SettingsMenu } from "@/components/layout/settings-menu";
import { t } from "@/lib/i18n";

/**
 * Top bar for every width. The brand and the two public destinations sit on the left; a quick
 * search box (desktop, hidden on `/stories` which owns the full search form) or a search icon
 * (phone), the notification bell, the settings menu (theme, density) and the session menu sit on
 * the right. Phones keep the same controls and use the bottom tab bar for navigation.
 *
 * The search form sits outside the `Primary` nav landmark: the navigation test asserts that
 * landmark carries exactly the two destination links.
 */
export function SiteHeader() {
  return (
    <header className="sticky top-0 z-40 border-b border-border/80 bg-background/90 backdrop-blur">
      <div className="mx-auto flex h-(--density-nav) max-w-7xl items-center gap-(--density-gap) px-4 sm:px-6 lg:px-8">
        <Link
          href="/"
          className="flex items-center gap-(--density-gap) font-heading text-base font-semibold tracking-tight"
        >
          <span
            aria-hidden="true"
            className="grid size-7 place-items-center rounded-full bg-primary text-[11px] font-bold text-primary-foreground"
          >
            K
          </span>
          <span>{t("app.name")}</span>
          <span className="sr-only">{t("shell.brandHome")}</span>
        </Link>

        <nav
          aria-label={t("shell.primaryNavigation")}
          className="ml-4 hidden items-center gap-1 md:flex"
        >
          {primaryNavItems.map((item) => (
            <NavLink key={item.href} label={item.label} href={item.href} />
          ))}
        </nav>

        <div className="ml-auto flex items-center gap-(--density-gap)">
          <HeaderSearch />
          <Link
            href="/stories"
            aria-label={t("stories.search.label")}
            className="inline-flex size-9 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-muted hover:text-foreground md:hidden"
          >
            <SearchIcon aria-hidden="true" className="size-4" />
          </Link>
          <NotificationBell />
          <SettingsMenu />
          <AccountMenu />
        </div>
      </div>
    </header>
  );
}
