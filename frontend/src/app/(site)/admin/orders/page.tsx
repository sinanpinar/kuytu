import type { Metadata } from "next";

import { OrdersTable } from "@/components/admin/orders-table";
import { Pager } from "@/components/pagination/pager";
import { SelectField } from "@/components/ui/select-field";
import { getAdminOrders } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { isOrderType, ORDER_TYPES, ORDER_TYPE_LABELS } from "@/lib/order-type";
import { parseSkip } from "@/lib/search-params";
import { noIndexMetadata } from "@/lib/seo";
import { ORDER_STATUS, presentStatus } from "@/lib/status";

/** The page size this list asks for; the pager and `parseSkip` must agree on it (ADR-115). */
const PAGE_SIZE = 50;

type Props = {
  searchParams: Promise<{
    status?: string;
    order_type?: string;
    payment_flag?: string;
    sort?: string;
    order?: string;
    skip?: string;
  }>;
};

/**
 * The statuses an order can hold, taken from the one map that renders them.
 *
 * The list used to be written out by hand and offered `cancelled`, which `ck_orders_status` does
 * not allow: an operator who picked it got a silently empty table. `created` and `chargeback` were
 * missing for the same reason — a hand-written copy of a database vocabulary drifts. Deriving the
 * options from `ORDER_STATUS` means the filter can only offer a value the column accepts.
 */
const STATUS_OPTIONS = Object.keys(ORDER_STATUS);

const PAYMENT_FLAGS = ["underpaid", "overpaid", "late", "review", "manual_refund"] as const;

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("admin.ordersTitle"), t("admin.ordersDescription"), "/admin/orders");
}

export default async function AdminOrdersPage({ searchParams }: Props) {
  const raw = await searchParams;
  const { status, payment_flag: paymentFlag, sort, order } = raw;
  // `order_type` is a closed set the API answers with `422` for anything else, and the client
  // replaces a failed body with `[]` — an unknown value would render "No orders yet" instead of a
  // refusal. Dropping it is the same "an unknown parameter is no filter" rule the other lists
  // follow, and the select cannot produce one (ADR-118).
  const orderType = isOrderType(raw.order_type) ? raw.order_type : undefined;
  const skip = parseSkip(raw, PAGE_SIZE);
  const token = await readAccessToken();
  const page = token
    ? await getAdminOrders(token, {
        status: status || undefined,
        orderType,
        paymentFlag,
        sort,
        order,
        skip,
        limit: PAGE_SIZE,
      })
    : { orders: [], total: null };
  const orders = page.orders;

  // A hand-edited or stale `skip` can land past the last page; say so instead of pretending the
  // table is empty.
  const pastLastPage = orders.length === 0 && skip > 0;
  // Only a page with rows has a range: an empty page past the end would otherwise read "51–50 of 3".
  const range =
    page.total === null || orders.length === 0
      ? null
      : t("admin.rangeLabel")
          .replace("{from}", formatNumber(skip + 1))
          .replace("{to}", formatNumber(skip + orders.length))
          .replace("{total}", formatNumber(page.total));

  return (
    <section className="flex flex-col gap-(--density-gap)">
      <div className="flex flex-col gap-1">
        <h2 className="font-heading text-lg font-medium tracking-tight">
          {t("admin.ordersTitle")}
        </h2>
        <p className="text-sm text-muted-foreground">{t("admin.ordersDescription")}</p>
      </div>

      <form method="get" className="flex flex-wrap items-end gap-2">
        {/*
          The table sorts through `useAdminSorting`, which writes `sort`/`order` to the URL. Without
          them here, submitting this form dropped the operator's ordering — the same silent
          re-scope ADR-115 fixed on the pager links (ADR-118).
        */}
        {sort ? <input type="hidden" name="sort" value={sort} /> : null}
        {order ? <input type="hidden" name="order" value={order} /> : null}
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          {t("money.orderStatus")}
          <SelectField
            name="status"
            defaultValue={status ?? ""}
            placeholder={t("moderation.allStatuses")}
            className="px-2"
            options={[
              { value: "", label: t("moderation.allStatuses") },
              ...STATUS_OPTIONS.map((option) => ({
                value: option,
                label: presentStatus(ORDER_STATUS, option).label,
              })),
            ]}
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          {t("money.orderType")}
          <SelectField
            name="order_type"
            defaultValue={orderType ?? ""}
            placeholder={t("admin.allOrderTypes")}
            className="px-2"
            options={[
              { value: "", label: t("admin.allOrderTypes") },
              ...ORDER_TYPES.map((value) => ({
                value,
                label: t(ORDER_TYPE_LABELS[value]),
              })),
            ]}
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          {t("admin.paymentIssue")}
          <SelectField
            name="payment_flag"
            defaultValue={paymentFlag ?? ""}
            placeholder={t("admin.allPaymentIssues")}
            className="px-2"
            options={[
              { value: "", label: t("admin.allPaymentIssues") },
              ...PAYMENT_FLAGS.map((option) => ({
                value: option,
                label: t(`admin.paymentIssues.${option}`),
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

      {range ? <p className="text-xs text-muted-foreground tabular-nums">{range}</p> : null}

      {pastLastPage ? (
        <p className="text-sm text-muted-foreground">{t("pagination.pastLastPage")}</p>
      ) : null}

      <OrdersTable rows={orders} />

      {page.total !== null && page.total > 0 ? (
        <Pager
          basePath="/admin/orders"
          // `sort`/`order` live in the URL (the table writes them), so a page link that dropped
          // them would silently re-sort the list under the operator (ADR-115).
          query={{ status, order_type: orderType, payment_flag: paymentFlag, sort, order }}
          skip={skip}
          limit={PAGE_SIZE}
          hasNext={skip + orders.length < page.total}
          total={page.total}
        />
      ) : null}
    </section>
  );
}
