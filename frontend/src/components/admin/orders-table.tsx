"use client";

import type { ColumnDef } from "@tanstack/react-table";
import { useRouter } from "next/navigation";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/admin/data-table";
import { useAdminSorting } from "@/components/admin/use-admin-sorting";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { StatusBadge } from "@/components/ui/status-badge";
import { Textarea } from "@/components/ui/textarea";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { AdminOrder } from "@/lib/api/admin";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { formatMoney } from "@/lib/money";
import { orderTypeLabel } from "@/lib/order-type";
import { ORDER_STATUS } from "@/lib/status";

function RefundButton({ orderId }: { orderId: number }) {
  const router = useRouter();
  const [pending, setPending] = useState(false);

  async function refund() {
    setPending(true);
    const { error, response } = await browserApi.POST("/api/v1/admin/orders/{order_id}/refund", {
      params: { path: { order_id: orderId } },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("admin.refundDone"));
    setPending(false);
    router.refresh();
  }

  return (
    <AlertDialog>
      <AlertDialogTrigger
        render={
          <Button size="xs" variant="destructive" disabled={pending}>
            {t("admin.refund")}
          </Button>
        }
      />
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{t("admin.refundConfirmTitle")}</AlertDialogTitle>
          <AlertDialogDescription>{t("admin.refundConfirmDescription")}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>{t("reader.cancel")}</AlertDialogCancel>
          <AlertDialogAction onClick={() => void refund()}>{t("admin.refund")}</AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

/** Manual approve / reject for an order the provider flagged for review. */
function DecisionButtons({ order }: { order: AdminOrder }) {
  const router = useRouter();
  const [pending, setPending] = useState(false);
  const [note, setNote] = useState("");

  async function decide(action: "approve" | "reject") {
    setPending(true);
    // The reason is optional, but when the operator wrote one it must reach the server: the endpoint
    // stores it on the order and in the audit log (F-102). `undefined` (not `""`) keeps a bodyless
    // call bodyless.
    const reason = note.trim() ? note.trim() : undefined;
    const { error, response } =
      action === "approve"
        ? await browserApi.POST("/api/v1/admin/orders/{order_id}/approve", {
            params: { path: { order_id: order.id } },
            body: reason ? { note: reason } : undefined,
          })
        : await browserApi.POST("/api/v1/admin/orders/{order_id}/reject", {
            params: { path: { order_id: order.id } },
            body: reason ? { note: reason } : undefined,
          });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(action === "approve" ? t("admin.approved") : t("admin.rejected"));
    setPending(false);
    setNote("");
    router.refresh();
  }

  return (
    <div className="flex flex-wrap gap-1">
      <AlertDialog>
        <AlertDialogTrigger
          render={
            <Button size="xs" disabled={pending}>
              {t("admin.approve")}
            </Button>
          }
        />
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("admin.approveConfirmTitle")}</AlertDialogTitle>
            <AlertDialogDescription>{t("admin.approveConfirmDescription")}</AlertDialogDescription>
          </AlertDialogHeader>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor={`approve-note-${order.id}`}>{t("admin.decisionNote")}</Label>
            <Textarea
              id={`approve-note-${order.id}`}
              rows={3}
              value={note}
              maxLength={500}
              disabled={pending}
              onChange={(event) => setNote(event.target.value)}
            />
            <span className="text-xs text-muted-foreground">{t("admin.decisionNoteHint")}</span>
          </div>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={pending}>{t("reader.cancel")}</AlertDialogCancel>
            <AlertDialogAction disabled={pending} onClick={() => void decide("approve")}>
              {t("admin.approve")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      <AlertDialog>
        <AlertDialogTrigger
          render={
            <Button size="xs" variant="outline" disabled={pending}>
              {t("admin.reject")}
            </Button>
          }
        />
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("admin.rejectConfirmTitle")}</AlertDialogTitle>
            <AlertDialogDescription>{t("admin.rejectConfirmDescription")}</AlertDialogDescription>
          </AlertDialogHeader>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor={`reject-note-${order.id}`}>{t("admin.decisionNote")}</Label>
            <Textarea
              id={`reject-note-${order.id}`}
              rows={3}
              value={note}
              maxLength={500}
              disabled={pending}
              onChange={(event) => setNote(event.target.value)}
            />
            <span className="text-xs text-muted-foreground">{t("admin.decisionNoteHint")}</span>
          </div>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={pending}>{t("reader.cancel")}</AlertDialogCancel>
            <AlertDialogAction disabled={pending} onClick={() => void decide("reject")}>
              {t("admin.reject")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

function OrderActions({ order }: { order: AdminOrder }) {
  return (
    <div className="flex flex-wrap gap-1">
      {order.requires_review ? <DecisionButtons order={order} /> : null}
      {order.status === "paid" ? <RefundButton orderId={order.id} /> : null}
    </div>
  );
}

/** All orders, with manual decisions for flagged rows and a refund action on paid ones. */
export function OrdersTable({ rows }: { rows: AdminOrder[] }) {
  const { sorting, onSortingChange } = useAdminSorting([{ id: "id", desc: true }]);
  const columns = useMemo<ColumnDef<AdminOrder, unknown>[]>(
    () => [
      { accessorKey: "id", header: "ID", cell: (info) => `#${info.getValue<number>()}` },
      { accessorKey: "user_id", header: t("admin.user") },
      {
        accessorKey: "order_type",
        header: t("money.orderType"),
        cell: (info) => orderTypeLabel(String(info.getValue())),
      },
      {
        accessorKey: "status",
        header: t("money.orderStatus"),
        cell: (info) => <StatusBadge value={String(info.getValue())} map={ORDER_STATUS} />,
      },
      {
        accessorKey: "provider_status",
        header: t("admin.providerStatus"),
        cell: (info) => (info.getValue() ? String(info.getValue()) : "—"),
      },
      {
        accessorKey: "amount",
        header: t("money.orderAmount"),
        cell: (info) => formatMoney(String(info.getValue()), info.row.original.currency),
      },
      {
        accessorKey: "paid_amount",
        header: t("admin.receivedAmount"),
        cell: (info) =>
          info.getValue()
            ? formatMoney(
                String(info.getValue()),
                info.row.original.paid_currency ?? info.row.original.currency,
              )
            : "—",
      },
      {
        accessorKey: "payment_note",
        header: t("admin.paymentNote"),
        cell: (info) => {
          const note = info.getValue<string | null>();
          if (!note) return "—";
          return <span className="line-clamp-2 max-w-64 text-xs">{note}</span>;
        },
      },
      {
        accessorKey: "created_at",
        header: t("admin.when"),
        cell: (info) => formatDate(String(info.getValue())),
      },
      {
        id: "actions",
        header: "",
        enableSorting: false,
        cell: (info) => <OrderActions order={info.row.original} />,
      },
    ],
    [],
  );

  return (
    <DataTable
      data={rows}
      columns={columns}
      label={t("admin.ordersTitle")}
      emptyMessage={t("money.ordersEmpty")}
      initialSorting={[{ id: "id", desc: true }]}
      sorting={sorting}
      onSortingChange={onSortingChange}
      renderCard={(order) => (
        <div className="flex flex-col gap-2 text-sm">
          <span className="flex items-center justify-between gap-2">
            <span className="font-mono text-xs text-muted-foreground">#{order.id}</span>
            <span className="flex gap-1">
              <StatusBadge value={order.status} map={ORDER_STATUS} />
              {order.requires_review ? (
                <Badge variant="outline">{t("admin.needsReview")}</Badge>
              ) : null}
              {order.manual_refund_required ? (
                <Badge variant="outline">{t("admin.manualRefund")}</Badge>
              ) : null}
            </span>
          </span>
          <span>{orderTypeLabel(order.order_type)}</span>
          {order.provider_status ? (
            <span className="text-xs text-muted-foreground">{order.provider_status}</span>
          ) : null}
          <span className="flex items-center justify-between gap-2">
            <span className="text-xs text-muted-foreground">{formatDate(order.created_at)}</span>
            <span className="font-mono">{formatMoney(order.amount, order.currency)}</span>
          </span>
          {order.payment_note ? (
            <span className="text-xs text-muted-foreground">{order.payment_note}</span>
          ) : null}
          <OrderActions order={order} />
        </div>
      )}
    />
  );
}
