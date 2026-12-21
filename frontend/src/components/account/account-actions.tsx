"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { logoutAllSessions, logoutCurrentSession } from "@/lib/auth/client";
import { t } from "@/lib/i18n";

type Pending = "current" | "all" | null;

/**
 * Sign out of this device or everywhere. The TanStack Query cache is cleared in both cases so
 * no personalized data survives on a shared device (memory-bank/reference/frontend.md).
 */
export function AccountActions() {
  const router = useRouter();
  const queryClient = useQueryClient();
  const [pending, setPending] = useState<Pending>(null);

  async function signOut(scope: "current" | "all") {
    setPending(scope);
    if (scope === "all") {
      await logoutAllSessions();
    } else {
      await logoutCurrentSession();
    }

    // Clear even when the request failed: the cookies are gone server-side or the session is dead.
    queryClient.clear();
    router.push("/");
    router.refresh();
  }

  return (
    <div className="flex flex-wrap gap-2">
      <Button
        variant="outline"
        size="sm"
        disabled={pending !== null}
        onClick={() => void signOut("current")}
      >
        {t("account.logout")}
      </Button>
      <Button
        variant="ghost"
        size="sm"
        disabled={pending !== null}
        onClick={() => void signOut("all")}
      >
        {t("account.logoutAll")}
      </Button>
    </div>
  );
}
