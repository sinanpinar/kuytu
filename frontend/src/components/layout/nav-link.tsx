"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";

import type { MessagePath } from "@/lib/i18n";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Props = {
  /** Primitives only: a Server Component may not pass component references to a client one. */
  label: MessagePath;
  href: string;
  className?: string;
};

/** Desktop navigation link; marks the active destination for sighted and screen-reader users. */
export function NavLink({ label, href, className }: Props) {
  const pathname = usePathname();
  const isActive = href === "/" ? pathname === "/" : pathname.startsWith(href);

  return (
    <Link
      href={href}
      aria-current={isActive ? "page" : undefined}
      className={cn(
        "rounded-full px-3 py-1.5 text-sm font-medium transition-colors",
        isActive
          ? "bg-accent text-accent-foreground"
          : "text-muted-foreground hover:text-foreground",
        className,
      )}
    >
      {t(label)}
    </Link>
  );
}
