import { BookOpenIcon, HomeIcon } from "lucide-react";

import type { MessagePath } from "@/lib/i18n";

export type NavItem = {
  /** Message key for the visible label, so navigation copy stays in one catalogue. */
  label: MessagePath;
  href: string;
  icon: typeof HomeIcon;
};

/**
 * Public destinations only. Personal pages (library, account) live in the account menu and are
 * shown after signing in, so a visitor is never sent to a page that would only redirect.
 */
export const primaryNavItems: readonly NavItem[] = [
  { label: "nav.home", href: "/", icon: HomeIcon },
  { label: "nav.stories", href: "/stories", icon: BookOpenIcon },
];
