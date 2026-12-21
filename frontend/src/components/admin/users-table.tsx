"use client";

import type { ColumnDef } from "@tanstack/react-table";
import Link from "next/link";
import { useMemo } from "react";

import { DataTable } from "@/components/admin/data-table";
import { useAdminSorting } from "@/components/admin/use-admin-sorting";
import { Badge } from "@/components/ui/badge";
import { buttonVariants } from "@/components/ui/button";
import type { AdminUser } from "@/lib/api/admin";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/** Sanction state as one badge; the row links to the detail page for the full picture. */
function SanctionBadge({ user }: { user: AdminUser }) {
  if (user.banned_at) return <Badge variant="destructive">{t("admin.userStatusBanned")}</Badge>;
  if (user.suspended_until) {
    return <Badge variant="outline">{t("admin.userStatusSuspended")}</Badge>;
  }
  if (user.is_shadow_banned) {
    return <Badge variant="outline">{t("admin.userStatusShadowBanned")}</Badge>;
  }
  return (
    <Badge variant="outline" className="border-transparent bg-success/10 text-success">
      {t("admin.userStatusActive")}
    </Badge>
  );
}

/** Account directory: search results with server-side sorting and a link into each account. */
export function UsersTable({ rows }: { rows: AdminUser[] }) {
  const { sorting, onSortingChange } = useAdminSorting([{ id: "id", desc: true }]);
  const columns = useMemo<ColumnDef<AdminUser, unknown>[]>(
    () => [
      { accessorKey: "id", header: "ID", cell: (info) => `#${info.getValue<number>()}` },
      {
        accessorKey: "username",
        header: t("account.username"),
        cell: (info) => (
          <span className="flex flex-col">
            <span className="font-medium">@{String(info.getValue())}</span>
            <span className="text-xs text-muted-foreground">
              {info.row.original.display_name ?? "—"}
            </span>
          </span>
        ),
      },
      { accessorKey: "email", header: t("account.email") },
      {
        accessorKey: "role",
        header: t("account.role"),
        cell: (info) => <span className="capitalize">{String(info.getValue())}</span>,
      },
      {
        id: "state",
        header: t("admin.usersStatusFilter"),
        enableSorting: false,
        cell: (info) => <SanctionBadge user={info.row.original} />,
      },
      {
        accessorKey: "created_at",
        header: t("account.joined"),
        cell: (info) => formatDate(String(info.getValue())),
      },
      {
        id: "actions",
        header: "",
        enableSorting: false,
        cell: (info) => (
          <Link
            href={`/admin/users/${info.row.original.id}`}
            className={cn(buttonVariants({ variant: "outline", size: "xs" }), "w-fit")}
          >
            {t("admin.usersOpen")}
          </Link>
        ),
      },
    ],
    [],
  );

  return (
    <DataTable
      data={rows}
      columns={columns}
      label={t("admin.usersTitle")}
      emptyMessage={t("admin.usersEmpty")}
      initialSorting={[{ id: "id", desc: true }]}
      sorting={sorting}
      onSortingChange={onSortingChange}
      renderCard={(user) => (
        <div className="flex flex-col gap-2 text-sm">
          <span className="flex items-center justify-between gap-2">
            <span className="font-mono text-xs text-muted-foreground">#{user.id}</span>
            <SanctionBadge user={user} />
          </span>
          <span className="font-medium">@{user.username}</span>
          <span className="text-xs text-muted-foreground">{user.email}</span>
          <span className="flex items-center justify-between gap-2">
            <span className="text-xs text-muted-foreground">{formatDate(user.created_at)}</span>
            <span className="text-xs capitalize">{user.role}</span>
          </span>
          <Link
            href={`/admin/users/${user.id}`}
            className={cn(buttonVariants({ variant: "outline", size: "xs" }), "w-fit")}
          >
            {t("admin.usersOpen")}
          </Link>
        </div>
      )}
    />
  );
}
