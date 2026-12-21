"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { NotificationRow } from "@/components/notifications/notification-row";
import { Button, buttonVariants } from "@/components/ui/button";
import { useInvalidateNotifications } from "@/hooks/use-notifications";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";
import { groupByDay, type Notification } from "@/lib/notifications";
import { cn } from "@/lib/utils";

const PAGE_SIZE = 50;

export type NotificationFilter = "all" | "unread";

const FILTER_LINKS: Record<NotificationFilter, string> = {
  all: "/account/notifications",
  unread: "/account/notifications?filter=unread",
};

/**
 * The full history. The filter lives in the URL (so the back button and a shared link work), the
 * server already applied it, and this component only appends further pages.
 */
export function NotificationList({
  initial,
  filter,
  unread = 0,
}: {
  initial: Notification[];
  filter: NotificationFilter;
  /** Unread total for the "Unread" tab badge; the header already shows it beside the actions. */
  unread?: number;
}) {
  const router = useRouter();
  const invalidate = useInvalidateNotifications();
  const [items, setItems] = useState(initial);
  const [loading, setLoading] = useState(false);
  // A full page means there may be more; the API returns no total, so this is the honest signal.
  const [hasMore, setHasMore] = useState(initial.length >= PAGE_SIZE);

  const groups = groupByDay(items);

  async function loadMore() {
    setLoading(true);
    const { data, error, response } = await browserApi.GET("/api/v1/notifications", {
      params: {
        query: {
          skip: items.length,
          limit: PAGE_SIZE,
          ...(filter === "unread" ? { unread_only: true } : {}),
        },
      },
    });
    setLoading(false);
    if (!data) {
      toast.error(mutationFailure(response, error).message);
      return;
    }
    // A row can move between pages while the reader scrolls; the id filter keeps the list unique.
    setItems((current) => {
      const seen = new Set(current.map((item) => item.id));
      return [...current, ...data.filter((item) => !seen.has(item.id))];
    });
    setHasMore(data.length >= PAGE_SIZE);
  }

  function markLocal(id: number) {
    setItems((current) =>
      current.map((item) => (item.id === id ? { ...item, is_read: true } : item)),
    );
    void invalidate();
    // An unread-only list has to drop the row, which only the server view can do correctly.
    if (filter === "unread") router.refresh();
  }

  return (
    <div className="flex flex-col gap-(--density-stack)">
      <nav
        aria-label={t("notifications.filterLabel")}
        className="inline-flex w-fit items-center gap-1 rounded-lg bg-muted p-[3px]"
      >
        {(["all", "unread"] as const).map((value) => {
          const active = filter === value;
          return (
            <Link
              key={value}
              href={FILTER_LINKS[value]}
              aria-current={active ? "page" : undefined}
              className={cn(
                "inline-flex h-6 items-center rounded-md px-2.5 text-xs font-medium transition-colors",
                active
                  ? "bg-background text-foreground shadow-xs"
                  : "text-muted-foreground hover:text-foreground",
              )}
            >
              {t(value === "all" ? "notifications.filters.all" : "notifications.filters.unread")}
              {value === "unread" && unread > 0 ? (
                <span className="ml-1 rounded-full bg-primary/15 px-1.5 text-[10px] font-semibold tabular-nums text-primary">
                  {unread > 99 ? "99+" : unread}
                </span>
              ) : null}
            </Link>
          );
        })}
      </nav>

      {items.length === 0 ? (
        <div className="flex flex-col items-start gap-2 rounded-xl border border-dashed border-border p-(--density-inset)">
          <p className="text-sm font-medium">
            {t(filter === "unread" ? "notifications.unreadEmptyTitle" : "notifications.emptyTitle")}
          </p>
          <p className="text-sm text-muted-foreground">
            {t(
              filter === "unread"
                ? "notifications.unreadEmptyDescription"
                : "notifications.emptyDescription",
            )}
          </p>
          {filter === "unread" ? (
            <Link
              href="/account/notifications"
              className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
            >
              {t("notifications.showAll")}
            </Link>
          ) : null}
        </div>
      ) : (
        <div className="flex flex-col gap-(--density-section)">
          {groups.map((group) => (
            <section
              key={group.key}
              aria-labelledby={`notifications-${group.key}`}
              className="flex flex-col gap-2"
            >
              <h2
                id={`notifications-${group.key}`}
                className="text-xs font-medium tracking-wide text-muted-foreground uppercase"
              >
                {t(group.label)}
              </h2>
              <ul className="divide-y divide-border overflow-hidden rounded-xl border border-border">
                {group.items.map((item) => (
                  <li key={item.id}>
                    <NotificationRow item={item} onRead={markLocal} />
                  </li>
                ))}
              </ul>
            </section>
          ))}

          {hasMore ? (
            <div className="flex justify-center">
              <Button
                variant="outline"
                size="sm"
                disabled={loading}
                onClick={() => void loadMore()}
              >
                {loading ? t("notifications.loadingMore") : t("notifications.loadMore")}
              </Button>
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
}
