"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";

import { primaryNavItems } from "@/components/layout/nav-items";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/**
 * Mobile navigation: the public destinations only (personal pages stay in the account menu),
 * thumb reachable and safe-area aware. Hidden from `md` up, where the header navigation takes
 * over.
 */
export function MobileTabBar() {
  const pathname = usePathname();

  return (
    <nav
      aria-label={t("shell.mobileNavigation")}
      className="fixed inset-x-0 bottom-0 z-40 border-t border-border bg-background/95 pb-[env(safe-area-inset-bottom)] backdrop-blur md:hidden"
    >
      <ul className="grid auto-cols-fr grid-flow-col">
        {primaryNavItems.map((item) => {
          const Icon = item.icon;
          const isActive = item.href === "/" ? pathname === "/" : pathname.startsWith(item.href);

          return (
            <li key={item.href}>
              <Link
                href={item.href}
                aria-current={isActive ? "page" : undefined}
                className={cn(
                  "flex min-h-11 flex-col items-center justify-center gap-1 px-1 py-2 text-[11px] leading-none",
                  isActive ? "text-primary" : "text-muted-foreground",
                )}
              >
                <Icon aria-hidden="true" className="size-5" />
                <span>{t(item.label)}</span>
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
