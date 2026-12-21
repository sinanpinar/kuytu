"use client";

import Link from "next/link";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { formatDateTime, formatRelativeTime } from "@/lib/format";
import { useMounted } from "@/hooks/use-mounted";
import { t } from "@/lib/i18n";
import {
  notificationDetail,
  notificationHref,
  notificationPresentation,
  type Notification,
} from "@/lib/notifications";
import { cn } from "@/lib/utils";

/**
 * One notification. The whole row is a link to the thing it is about; opening an unread row also
 * marks it read (fire-and-forget: a failed PATCH must not block navigation, the badge refresh
 * will simply show it again). The explicit button stays for keyboard users who want to clear a
 * row without leaving the page.
 */
export function NotificationRow({
  item,
  onRead,
  compact = false,
}: {
  item: Notification;
  onRead?: (id: number) => void;
  compact?: boolean;
}) {
  const mounted = useMounted();
  const [pending, setPending] = useState(false);
  const { icon: Icon, label } = notificationPresentation(item.type);
  const detail = notificationDetail(item);
  const href = notificationHref(item);

  async function markRead(event: React.MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
    setPending(true);
    const { error, response } = await browserApi.PATCH(
      "/api/v1/notifications/{notification_id}/read",
      { params: { path: { notification_id: item.id } } },
    );
    setPending(false);
    if (!response.ok) {
      // The row keeps its unread state; the toast explains why rather than lying.
      toast.error(mutationFailure(response, error).message);
      return;
    }
    onRead?.(item.id);
  }

  /** Following the link is the intent; the read flag follows in the background. */
  function markReadOnOpen() {
    if (item.is_read) return;
    void browserApi
      .PATCH("/api/v1/notifications/{notification_id}/read", {
        params: { path: { notification_id: item.id } },
      })
      .then(() => onRead?.(item.id))
      .catch(() => undefined);
  }

  return (
    <div
      className={cn(
        "group/row relative flex items-start gap-3 transition-colors",
        compact ? "px-3 py-2.5" : "px-(--density-inset) py-3",
        item.is_read ? "bg-transparent" : "bg-primary/[0.04]",
      )}
    >
      {!item.is_read ? (
        <span aria-hidden="true" className="absolute inset-y-0 left-0 w-0.5 bg-primary" />
      ) : null}

      <span
        aria-hidden="true"
        className={cn(
          "mt-0.5 grid size-8 shrink-0 place-items-center rounded-full",
          item.is_read ? "bg-muted text-muted-foreground" : "bg-primary/10 text-primary",
        )}
      >
        <Icon className="size-4" />
      </span>

      <Link
        href={href}
        onClick={markReadOnOpen}
        className="flex min-w-0 flex-1 flex-col gap-0.5 outline-none focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        <span
          className={cn(
            "flex flex-wrap items-center gap-2 text-sm",
            item.is_read ? "font-normal" : "font-medium",
          )}
        >
          {t(label)}
          {!item.is_read ? <span className="sr-only">{t("notifications.unread")}</span> : null}
        </span>

        {detail ? (
          <span
            className={cn("line-clamp-2 text-xs text-muted-foreground", compact && "line-clamp-1")}
          >
            {detail}
          </span>
        ) : null}

        <time
          dateTime={item.created_at}
          title={formatDateTime(item.created_at)}
          className="text-xs text-muted-foreground/80"
        >
          {/* Relative time needs the client clock; before hydration the absolute date is shown
              so server and client HTML always match. */}
          {mounted ? formatRelativeTime(item.created_at) : formatDateTime(item.created_at)}
        </time>
      </Link>

      {item.is_read ? null : (
        <Button
          size="xs"
          variant="ghost"
          className="shrink-0 opacity-0 transition-opacity group-hover/row:opacity-100 focus-visible:opacity-100"
          disabled={pending}
          onClick={(event) => void markRead(event)}
        >
          {t("notifications.markRead")}
        </Button>
      )}
    </div>
  );
}
