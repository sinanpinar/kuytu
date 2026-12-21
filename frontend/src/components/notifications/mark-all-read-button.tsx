"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { useInvalidateNotifications } from "@/hooks/use-notifications";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";

/**
 * The one bulk action on the page. `router.refresh()` re-renders the server list afterwards, so
 * the rows turn read without the client having to reconstruct the grouping from scratch.
 */
export function MarkAllReadButton({ unread }: { unread: number }) {
  const router = useRouter();
  const invalidate = useInvalidateNotifications();
  const [pending, setPending] = useState(false);

  async function markAll() {
    setPending(true);
    const { data, error, response } = await browserApi.PATCH("/api/v1/notifications/read-all");
    setPending(false);
    if (!data) {
      toast.error(mutationFailure(response, error).message);
      return;
    }
    toast.success(data.updated > 0 ? t("notifications.markedAllRead") : t("notifications.allRead"));
    await invalidate();
    router.refresh();
  }

  return (
    <Button
      variant="outline"
      size="sm"
      disabled={unread === 0 || pending}
      onClick={() => void markAll()}
    >
      {pending ? t("notifications.markingAllRead") : t("notifications.markAllRead")}
    </Button>
  );
}
