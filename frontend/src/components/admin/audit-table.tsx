"use client";

import type { ColumnDef } from "@tanstack/react-table";
import { useMemo } from "react";

import { DataTable } from "@/components/admin/data-table";
import { useAdminSorting } from "@/components/admin/use-admin-sorting";
import type { AuditEntry } from "@/lib/api/admin";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";

/** Read-only audit trail. `details` is free-form JSON, so it is shown as a compact string. */
export function AuditTable({ rows }: { rows: AuditEntry[] }) {
  const { sorting, onSortingChange } = useAdminSorting([{ id: "created_at", desc: true }]);
  const columns = useMemo<ColumnDef<AuditEntry, unknown>[]>(
    () => [
      { accessorKey: "id", header: "ID", cell: (info) => `#${info.getValue<number>()}` },
      { accessorKey: "actor_id", header: t("admin.actor") },
      { accessorKey: "action", header: t("admin.action") },
      {
        id: "target",
        header: t("admin.target"),
        enableSorting: false,
        accessorFn: (row) => `${row.target_type} #${row.target_id}`,
      },
      {
        accessorKey: "created_at",
        header: t("admin.when"),
        cell: (info) => formatDate(String(info.getValue())),
      },
    ],
    [],
  );

  return (
    <DataTable
      data={rows}
      columns={columns}
      label={t("admin.auditTitle")}
      emptyMessage={t("admin.auditEmpty")}
      initialSorting={[{ id: "created_at", desc: true }]}
      sorting={sorting}
      onSortingChange={onSortingChange}
      renderCard={(entry) => (
        <div className="flex flex-col gap-1 text-sm">
          <span className="flex items-center justify-between gap-2">
            <span className="font-medium">{entry.action}</span>
            <span className="font-mono text-xs text-muted-foreground">#{entry.id}</span>
          </span>
          <span className="text-xs text-muted-foreground">
            {entry.target_type} #{entry.target_id} · {t("admin.actor")} {entry.actor_id}
          </span>
          <span className="text-xs text-muted-foreground">{formatDate(entry.created_at)}</span>
        </div>
      )}
    />
  );
}
