"use client";

import type { ColumnDef } from "@tanstack/react-table";
import { useRouter } from "next/navigation";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/admin/data-table";
import { useAdminSorting } from "@/components/admin/use-admin-sorting";
import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import { StatusBadge } from "@/components/ui/status-badge";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { AdminPayout } from "@/lib/api/admin";
import { formatCoins, formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { PAYOUT_STATUS, presentStatus } from "@/lib/status";

const STATUSES = ["approved", "paid", "rejected", "failed"] as const;

function PayoutStatus({ payout }: { payout: AdminPayout }) {
  const router = useRouter();
  const [status, setStatus] = useState<string>(STATUSES[0]);
  const [pending, setPending] = useState(false);

  async function update() {
    setPending(true);
    const { error, response } = await browserApi.PATCH(
      "/api/v1/admin/payout-requests/{payout_id}",
      { params: { path: { payout_id: payout.id } }, body: { status } },
    );

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("admin.statusUpdated"));
    setPending(false);
    router.refresh();
  }

  return (
    <span className="flex items-center gap-2">
      <SelectField
        aria-label={`${t("moderation.status")} #${payout.id}`}
        className="h-7 w-auto rounded-lg px-1 text-xs"
        value={status}
        onChange={setStatus}
        options={STATUSES.map((option) => ({
          value: option,
          label: presentStatus(PAYOUT_STATUS, option).label,
        }))}
      />
      <Button size="xs" disabled={pending} onClick={() => void update()}>
        {t("admin.updateStatus")}
      </Button>
    </span>
  );
}

/** Payout requests and their status transitions. */
export function PayoutsTable({ rows }: { rows: AdminPayout[] }) {
  const { sorting, onSortingChange } = useAdminSorting([{ id: "id", desc: true }]);
  const columns = useMemo<ColumnDef<AdminPayout, unknown>[]>(
    () => [
      { accessorKey: "id", header: "ID", cell: (info) => `#${info.getValue<number>()}` },
      { accessorKey: "user_id", header: t("admin.user") },
      {
        accessorKey: "amount",
        header: t("admin.amount"),
        cell: (info) => formatCoins(info.getValue<number>()),
      },
      {
        accessorKey: "status",
        header: t("moderation.status"),
        cell: (info) => <StatusBadge value={String(info.getValue())} map={PAYOUT_STATUS} />,
      },
      { accessorKey: "payment_method", header: t("studio.payoutMethod") },
      {
        accessorKey: "created_at",
        header: t("admin.when"),
        cell: (info) => formatDate(String(info.getValue())),
      },
      {
        id: "actions",
        header: "",
        enableSorting: false,
        cell: (info) => <PayoutStatus payout={info.row.original} />,
      },
    ],
    [],
  );

  return (
    <DataTable
      data={rows}
      columns={columns}
      label={t("admin.payoutsTitle")}
      emptyMessage={t("studio.requestsEmpty")}
      initialSorting={[{ id: "id", desc: true }]}
      sorting={sorting}
      onSortingChange={onSortingChange}
      renderCard={(payout) => (
        <div className="flex flex-col gap-2 text-sm">
          <span className="flex items-center justify-between gap-2">
            <span className="font-mono text-xs text-muted-foreground">#{payout.id}</span>
            <StatusBadge value={payout.status} map={PAYOUT_STATUS} />
          </span>
          <span className="flex items-center justify-between gap-2">
            <span className="text-xs text-muted-foreground">{formatDate(payout.created_at)}</span>
            <span className="font-mono">{formatCoins(payout.amount)}</span>
          </span>
          <PayoutStatus payout={payout} />
        </div>
      )}
    />
  );
}
