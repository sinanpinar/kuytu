"use client";

import { useQuery } from "@tanstack/react-query";
import { BellIcon, BellRingIcon } from "lucide-react";
import Link from "next/link";
import { useState } from "react";
import { toast } from "sonner";

import { NotificationRow } from "@/components/notifications/notification-row";
import { Badge } from "@/components/ui/badge";
import { Button, buttonVariants } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Skeleton } from "@/components/ui/skeleton";
import { useSession } from "@/hooks/use-session";
import {
  FEED_QUERY_KEY,
  UNREAD_QUERY_KEY,
  useInvalidateNotifications,
} from "@/hooks/use-notifications";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";
import type { Notification } from "@/lib/notifications";
import { cn } from "@/lib/utils";

const FEED_LIMIT = 6;

/**
 * Header bell. Shows the unread total as a badge and the newest few notifications in a popover;
 * "See all notifications" is the only way to the full page, which keeps the panel short.
 *
 * Anonymous visitors get nothing: a bell that only ever opens a login wall is noise next to the
 * sign-in button.
 */
export function NotificationBell() {
  const { user, isLoading } = useSession();
  const invalidate = useInvalidateNotifications();
  const [open, setOpen] = useState(false);

  const unread = useQuery({
    queryKey: UNREAD_QUERY_KEY,
    queryFn: async () => {
      const { data, response } = await browserApi.GET("/api/v1/notifications/unread-count");
      if (!data) throw new Error(String(response.status));
      return data.count;
    },
    enabled: Boolean(user),
    staleTime: 60_000,
    refetchOnWindowFocus: true,
  });

  const feed = useQuery({
    queryKey: FEED_QUERY_KEY,
    queryFn: async () => {
      const { data, response } = await browserApi.GET("/api/v1/notifications", {
        params: { query: { limit: FEED_LIMIT } },
      });
      if (!data) throw new Error(String(response.status));
      return data;
    },
    // The list is only read while the panel is open; the badge works on its own.
    enabled: Boolean(user) && open,
    staleTime: 15_000,
  });

  // A stable placeholder keeps the header from shifting while the session resolves.
  if (isLoading) {
    return <Skeleton className="size-8 rounded-lg" />;
  }
  if (!user) return null;

  const count = unread.data ?? 0;
  const label =
    count > 0
      ? `${t("notifications.bell")} — ${count} ${t("notifications.bellUnread")}`
      : t("notifications.bell");

  async function markAllRead() {
    const { data, error, response } = await browserApi.PATCH("/api/v1/notifications/read-all");
    if (!data) {
      toast.error(mutationFailure(response, error).message);
      return;
    }
    toast.success(data.updated > 0 ? t("notifications.markedAllRead") : t("notifications.allRead"));
    await invalidate();
  }
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        aria-label={label}
        className={cn(buttonVariants({ variant: "outline", size: "icon-sm" }), "relative")}
      >
        {count > 0 ? (
          <BellRingIcon aria-hidden="true" className="size-4" />
        ) : (
          <BellIcon aria-hidden="true" className="size-4" />
        )}
        {count > 0 ? (
          <span
            aria-hidden="true"
            className="absolute -top-1 -right-1 grid h-4 min-w-4 place-items-center rounded-full bg-primary px-1 text-[10px] leading-none font-semibold text-primary-foreground tabular-nums"
          >
            {count > 9 ? "9+" : count}
          </span>
        ) : null}
      </PopoverTrigger>

      <PopoverContent className="w-[22rem] max-w-[calc(100vw-2rem)] overflow-hidden p-0">
        <div className="flex items-center justify-between gap-2 border-b border-border px-3 py-2">
          <h2 className="flex items-center gap-2 font-heading text-sm font-medium">
            {t("notifications.title")}
            {count > 0 ? <Badge variant="secondary">{count}</Badge> : null}
          </h2>
          <Button
            size="xs"
            variant="ghost"
            disabled={count === 0}
            onClick={() => void markAllRead()}
          >
            {t("notifications.markAllRead")}
          </Button>
        </div>

        <div className="max-h-80 overflow-y-auto">
          {feed.isPending ? (
            <div className="flex flex-col gap-2 p-3">
              {[0, 1, 2].map((row) => (
                <div key={row} className="flex items-center gap-3">
                  <Skeleton className="size-8 rounded-full" />
                  <div className="flex flex-1 flex-col gap-1">
                    <Skeleton className="h-3 w-24" />
                    <Skeleton className="h-3 w-40" />
                  </div>
                </div>
              ))}
              <span className="sr-only">{t("notifications.bellLoading")}</span>
            </div>
          ) : feed.isError ? (
            <div className="flex flex-col items-center gap-2 px-3 py-6 text-center">
              <p className="text-sm text-muted-foreground">{t("notifications.bellLoadFailed")}</p>
              <Button size="sm" variant="outline" onClick={() => void feed.refetch()}>
                {t("notifications.retry")}
              </Button>
            </div>
          ) : (feed.data ?? []).length === 0 ? (
            <div className="flex flex-col items-center gap-1 px-3 py-8 text-center">
              <BellIcon aria-hidden="true" className="size-5 text-muted-foreground" />
              <p className="text-sm font-medium">{t("notifications.bellEmpty")}</p>
              <p className="text-xs text-muted-foreground">
                {t("notifications.bellEmptyDescription")}
              </p>
            </div>
          ) : (
            <ul className="divide-y divide-border">
              {(feed.data ?? []).map((item: Notification) => (
                <li key={item.id}>
                  <NotificationRow item={item} compact onRead={() => void invalidate()} />
                </li>
              ))}
            </ul>
          )}
        </div>

        <div className="border-t border-border p-1.5">
          <Link
            href="/account/notifications"
            onClick={() => setOpen(false)}
            className={cn(buttonVariants({ variant: "ghost", size: "sm" }), "w-full")}
          >
            {t("notifications.seeAll")}
          </Link>
        </div>
      </PopoverContent>
    </Popover>
  );
}
