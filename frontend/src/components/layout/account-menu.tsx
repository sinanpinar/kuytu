"use client";

import { useQueryClient } from "@tanstack/react-query";
import {
  LogOutIcon,
  PenLineIcon,
  ShieldCheckIcon,
  ShieldIcon,
  SparklesIcon,
  UserIcon,
  WalletIcon,
} from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { buttonVariants } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useSession } from "@/hooks/use-session";
import { logoutAllSessions, logoutCurrentSession } from "@/lib/auth/client";
import { t } from "@/lib/i18n";
import { isRoleAtLeast } from "@/lib/roles";
import { cn } from "@/lib/utils";

/**
 * Session-aware entry point in the header: "Sign in" for visitors, a small menu for signed-in
 * users. Signing out clears the query cache so no personalized data survives on a shared device.
 */
export function AccountMenu() {
  const { user, isLoading } = useSession();
  const router = useRouter();
  const queryClient = useQueryClient();
  const [pending, setPending] = useState(false);

  async function signOut(all: boolean) {
    setPending(true);
    await (all ? logoutAllSessions() : logoutCurrentSession());
    queryClient.clear();
    router.push("/");
    router.refresh();
  }

  // Stable placeholder while the session is being read: no dead control, no wrong-state flash.
  if (isLoading) {
    return <span aria-hidden="true" className="size-8 rounded-full" />;
  }

  if (!user) {
    return (
      <Link
        href="/login"
        aria-label={t("auth.signIn")}
        className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
      >
        <UserIcon aria-hidden="true" className="size-4" />
        <span className="hidden lg:inline">{t("auth.signIn")}</span>
      </Link>
    );
  }

  const label = user.display_name ?? user.username;

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        className={cn(buttonVariants({ variant: "outline", size: "icon-sm" }))}
        aria-label={t("nav.account")}
      >
        <UserIcon aria-hidden="true" className="size-4" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-60">
        <DropdownMenuGroup>
          <DropdownMenuLabel className="truncate">{label}</DropdownMenuLabel>
          {/* The subscription is the one commercial action a reader takes often, so it comes
              first and carries the accent colour. */}
          <DropdownMenuItem
            className="bg-primary/10 font-medium text-primary focus:bg-primary/15"
            onClick={() => router.push("/subscription")}
          >
            <SparklesIcon aria-hidden="true" className="size-4" />
            {t("money.subscription")}
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          {/* Hubs only: library/settings live in the account tabs, earnings in the studio tabs
              and orders in the wallet tabs, so this menu never repeats them. */}
          <DropdownMenuItem onClick={() => router.push("/account")}>
            <UserIcon aria-hidden="true" className="size-4" />
            {t("nav.account")}
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => router.push("/studio")}>
            <PenLineIcon aria-hidden="true" className="size-4" />
            {t("studio.title")}
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => router.push("/wallet")}>
            <WalletIcon aria-hidden="true" className="size-4" />
            {t("money.walletTitle")}
          </DropdownMenuItem>
          {isRoleAtLeast(user.role, "moderator") ? (
            <DropdownMenuItem onClick={() => router.push("/moderation")}>
              <ShieldCheckIcon aria-hidden="true" className="size-4" />
              {t("nav.moderation")}
            </DropdownMenuItem>
          ) : null}
          {isRoleAtLeast(user.role, "admin") ? (
            <DropdownMenuItem onClick={() => router.push("/admin")}>
              <ShieldIcon aria-hidden="true" className="size-4" />
              {t("nav.admin")}
            </DropdownMenuItem>
          ) : null}
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuItem disabled={pending} onClick={() => void signOut(false)}>
          <LogOutIcon aria-hidden="true" className="size-4" />
          {t("account.logout")}
        </DropdownMenuItem>
        <DropdownMenuItem disabled={pending} onClick={() => void signOut(true)}>
          <LogOutIcon aria-hidden="true" className="size-4" />
          {t("account.logoutAll")}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
