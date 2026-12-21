import type { MessagePath } from "@/lib/i18n";
import { t } from "@/lib/i18n";

/**
 * The order-type vocabulary (ADR-118).
 *
 * `orders.order_type` is closed by `ck_orders_type` and validated by `ORDER_TYPES` in
 * `service::order` — two values, and anything else is a `422`. This map is the only place the
 * frontend names them, so the filter's options and every place that prints a type read the same
 * fact; before it, four surfaces printed the raw enum (`coin_purchase`) and one of them printed it
 * with underscores swapped for spaces.
 *
 * Typed as a `Record` over the union on purpose: adding a type to the column without a label here
 * is a compile error, which is the guarantee `lib/status.ts` has for its status maps.
 */
export type OrderType = "coin_purchase" | "subscription";

export const ORDER_TYPE_LABELS: Record<OrderType, MessagePath> = {
  coin_purchase: "money.orderTypes.coin_purchase",
  subscription: "money.orderTypes.subscription",
};

/** Every type the API accepts, in the order the filter offers them. */
export const ORDER_TYPES = Object.keys(ORDER_TYPE_LABELS) as OrderType[];

/** Whether a URL value is one the API will accept (anything else is a `422`, not an empty page). */
export function isOrderType(value: string | undefined): value is OrderType {
  return value !== undefined && ORDER_TYPES.includes(value as OrderType);
}

/**
 * The human name of an order type.
 *
 * An unknown value falls back to the raw identifier: the filter cannot produce one, but a stored
 * row from an older vocabulary should render as itself rather than crash the page.
 */
export function orderTypeLabel(value: string): string {
  return isOrderType(value) ? t(ORDER_TYPE_LABELS[value]) : value;
}
