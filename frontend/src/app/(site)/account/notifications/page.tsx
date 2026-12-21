import type { Metadata } from "next";

import { NotificationList, type NotificationFilter } from "@/components/account/notification-list";
import { MarkAllReadButton } from "@/components/notifications/mark-all-read-button";
import { Badge } from "@/components/ui/badge";
import { PageHeader } from "@/components/ui/page-header";
import { getNotifications, getUnreadNotificationCount } from "@/lib/api/reader";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import type { Notification } from "@/lib/notifications";
import { noIndexMetadata } from "@/lib/seo";

type Props = { searchParams: Promise<{ filter?: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("notifications.title"),
    t("notifications.description"),
    "/account/notifications",
  );
}

/** `?filter=unread` is applied by the API, so the page never renders rows it then hides. */
function parseFilter(raw: string | undefined): NotificationFilter {
  return raw === "unread" ? "unread" : "all";
}

export default async function NotificationsPage({ searchParams }: Props) {
  const { filter: rawFilter } = await searchParams;
  const filter = parseFilter(rawFilter);

  await requireUser(
    filter === "all" ? "/account/notifications" : "/account/notifications?filter=unread",
  );
  const token = await readAccessToken();

  const [notifications, unread] = token
    ? await Promise.all([
        getNotifications(token, { unreadOnly: filter === "unread" }),
        getUnreadNotificationCount(token),
      ])
    : ([[], 0] as [Notification[], number]);

  return (
    <div className="flex flex-col gap-(--density-section)">
      <PageHeader
        title={t("notifications.title")}
        description={t("notifications.description")}
        actions={
          <>
            {unread > 0 ? (
              <Badge variant="secondary">
                {unread} {t("notifications.unreadCount")}
              </Badge>
            ) : null}
            <MarkAllReadButton unread={unread} />
          </>
        }
      />

      {/* `key` remounts the list when the filter changes, so its local page state never leaks
          from "Unread" into "All". */}
      <NotificationList key={filter} initial={notifications} filter={filter} unread={unread} />
    </div>
  );
}
