import type { Metadata } from "next";

import { UsersTable } from "@/components/admin/users-table";
import { SelectField } from "@/components/ui/select-field";
import { getAdminUsers } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

type Props = {
  searchParams: Promise<{
    q?: string;
    role?: string;
    status?: string;
    sort?: string;
    order?: string;
  }>;
};

const ROLES = ["user", "author", "moderator", "admin"] as const;
const STATUSES = ["active", "banned", "suspended", "shadow_banned"] as const;

const STATUS_LABELS: Record<(typeof STATUSES)[number], string> = {
  active: "admin.userStatusActive",
  banned: "admin.userStatusBanned",
  suspended: "admin.userStatusSuspended",
  shadow_banned: "admin.userStatusShadowBanned",
};

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("admin.usersTitle"), t("admin.usersDescription"), "/admin/users");
}

/**
 * Account directory (ADR-035): the entry point to `/admin/users/[userId]`. Without it an admin
 * could only reach a role change or wallet adjustment by already knowing the numeric id.
 */
export default async function AdminUsersPage({ searchParams }: Props) {
  const { q, role, status, sort, order } = await searchParams;
  const token = await readAccessToken();
  const page = token
    ? await getAdminUsers(token, {
        q: q || undefined,
        role: role || undefined,
        status: status || undefined,
        sort,
        order,
      })
    : { users: [], total: null };

  return (
    <section className="flex flex-col gap-(--density-section)">
      <div className="flex flex-col gap-1">
        <h2 className="font-heading text-lg font-medium tracking-tight">{t("admin.usersTitle")}</h2>
        <p className="text-sm text-muted-foreground">{t("admin.usersDescription")}</p>
      </div>

      <form method="get" className="flex flex-wrap items-end gap-2">
        {/* Keep the current ordering across a filter submit. */}
        {sort ? <input type="hidden" name="sort" value={sort} /> : null}
        {order ? <input type="hidden" name="order" value={order} /> : null}
        <label className="flex min-w-56 flex-1 flex-col gap-1 text-xs text-muted-foreground">
          {t("admin.usersSearchLabel")}
          <input
            type="search"
            name="q"
            defaultValue={q ?? ""}
            placeholder={t("admin.usersSearchPlaceholder")}
            maxLength={100}
            className="h-8 rounded-lg border border-border bg-background px-3 text-sm text-foreground"
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          {t("admin.usersRoleFilter")}
          <SelectField
            name="role"
            defaultValue={role ?? ""}
            placeholder={t("admin.usersAllRoles")}
            className="px-2"
            options={[
              { value: "", label: t("admin.usersAllRoles") },
              ...ROLES.map((option) => ({ value: option, label: option })),
            ]}
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          {t("admin.usersStatusFilter")}
          <SelectField
            name="status"
            defaultValue={status ?? ""}
            placeholder={t("admin.usersAllStatuses")}
            className="px-2"
            options={[
              { value: "", label: t("admin.usersAllStatuses") },
              ...STATUSES.map((option) => ({
                value: option,
                label: t(STATUS_LABELS[option] as never),
              })),
            ]}
          />
        </label>
        <button
          type="submit"
          className="h-8 rounded-lg border border-border px-3 text-sm hover:bg-muted"
        >
          {t("moderation.filter")}
        </button>
      </form>

      {page.total !== null ? (
        <p className="text-xs text-muted-foreground">
          {t("admin.usersCount").replace("{count}", String(page.total))}
        </p>
      ) : null}

      <UsersTable rows={page.users} />
    </section>
  );
}
