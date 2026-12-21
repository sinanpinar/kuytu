"use client";

import type { ColumnDef } from "@tanstack/react-table";
import { useMemo } from "react";

import { DataTable } from "@/components/admin/data-table";
import { TaxonomyRowActions } from "@/components/admin/taxonomy-row-actions";
import { useAdminSorting } from "@/components/admin/use-admin-sorting";
import { Badge } from "@/components/ui/badge";
import type { AdminCategory, AdminTag } from "@/lib/api/admin";
import { t } from "@/lib/i18n";

const initialSorting = [{ id: "name", desc: false }];

/**
 * Categories or tags, inactive rows included (ADR-037).
 *
 * The public `/categories` and `/tags` answer only active rows, so a record switched off there
 * would be unreachable — and therefore permanently stuck. This table is the way back, and the
 * `Stories` column says how many published stories explain a refused deactivation.
 */
export function TaxonomyTable({
  kind,
  rows,
}: {
  kind: "category" | "tag";
  rows: (AdminCategory | AdminTag)[];
}) {
  const { sorting, onSortingChange } = useAdminSorting(initialSorting);

  const columns = useMemo<ColumnDef<AdminCategory | AdminTag, unknown>[]>(
    () => [
      { accessorKey: "id", header: "ID", cell: (info) => `#${info.getValue<number>()}` },
      {
        accessorKey: "name",
        header: t("admin.taxonomyName"),
        cell: (info) => <span className="font-medium">{String(info.getValue())}</span>,
      },
      {
        accessorKey: "slug",
        header: t("admin.taxonomySlug"),
        cell: (info) => (
          <span className="font-mono text-xs text-muted-foreground">{String(info.getValue())}</span>
        ),
      },
      {
        accessorKey: "usage_count",
        header: t("admin.taxonomyUsage"),
        cell: (info) => <span className="font-mono">{String(info.getValue())}</span>,
      },
      {
        accessorKey: "is_active",
        header: t("admin.active"),
        cell: (info) =>
          info.getValue<boolean>() ? (
            <Badge variant="default">{t("admin.active")}</Badge>
          ) : (
            <Badge variant="outline">{t("admin.userStatusInactive")}</Badge>
          ),
      },
      {
        id: "actions",
        header: "",
        enableSorting: false,
        cell: (info) => (
          <TaxonomyRowActions
            kind={kind}
            id={info.row.original.id}
            isActive={info.row.original.is_active}
            usageCount={info.row.original.usage_count}
          />
        ),
      },
    ],
    [kind],
  );

  return (
    <DataTable
      data={rows}
      columns={columns}
      label={kind === "category" ? t("admin.categoriesTitle") : t("admin.tagsTitle")}
      emptyMessage={t("admin.taxonomyEmpty")}
      initialSorting={initialSorting}
      sorting={sorting}
      onSortingChange={onSortingChange}
      renderCard={(row) => (
        <div className="flex flex-col gap-2 text-sm">
          <span className="flex items-center justify-between gap-2">
            <span className="font-mono text-xs text-muted-foreground">#{row.id}</span>
            {row.is_active ? (
              <Badge variant="default">{t("admin.active")}</Badge>
            ) : (
              <Badge variant="outline">{t("admin.userStatusInactive")}</Badge>
            )}
          </span>
          <span className="font-medium">{row.name}</span>
          <span className="font-mono text-xs text-muted-foreground">{row.slug}</span>
          <span className="flex items-center justify-between gap-2">
            <span className="text-xs text-muted-foreground">
              {t("admin.taxonomyUsage")}: {row.usage_count}
            </span>
            <TaxonomyRowActions
              kind={kind}
              id={row.id}
              isActive={row.is_active}
              usageCount={row.usage_count}
            />
          </span>
        </div>
      )}
    />
  );
}
