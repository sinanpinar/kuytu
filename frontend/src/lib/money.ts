/** Money helpers. Pure, so they can be unit tested and shared by server and client code. */

/**
 * Formats a backend amount (a decimal string) with the order's currency. An unknown currency
 * code falls back to `amount currency` instead of throwing, because providers decide it.
 */
export function formatMoney(amount: string, currency: string): string {
  const value = Number.parseFloat(amount);
  if (!Number.isFinite(value)) return `${amount} ${currency}`;

  try {
    return new Intl.NumberFormat("en-US", { style: "currency", currency }).format(value);
  } catch {
    return `${amount} ${currency}`;
  }
}

/** Order statuses where the payment is still in flight (waiting or confirming). */
export function isPendingOrder(status: string): boolean {
  return status === "pending" || status === "processing";
}

/** True when an order can no longer change (paid, failed, refunded, expired, cancelled). */
export function isSettledOrder(status: string): boolean {
  return !isPendingOrder(status);
}

/** Short label for an order status, used by the history and admin tables. */
export function orderStatusKey(
  status: string,
): "pending" | "processing" | "paid" | "failed" | "expired" | "refunded" | "cancelled" {
  if (status === "processing") return "processing";
  if (status === "paid") return "paid";
  if (status === "failed") return "failed";
  if (status === "expired") return "expired";
  if (status === "refunded") return "refunded";
  if (status === "cancelled") return "cancelled";
  return "pending";
}

/**
 * One key per user intent. The backend rejects keys outside `[A-Za-z0-9:_-]{8,100}`, which a
 * UUID satisfies; a retry of the same intent reuses the key held by the form.
 *
 * `crypto.randomUUID` only exists in secure contexts (HTTPS or a browser-trusted local
 * origin), so a deployment on a plain-HTTP hostname (and the browser test suite) needs the
 * `getRandomValues` fallback below. The final fallback keeps the key generation total.
 */
export function newIdempotencyKey(): string {
  const cryptoApi = globalThis.crypto;
  if (typeof cryptoApi?.randomUUID === "function") {
    return cryptoApi.randomUUID();
  }

  const bytes = new Uint8Array(16);
  if (typeof cryptoApi?.getRandomValues === "function") {
    cryptoApi.getRandomValues(bytes);
  } else {
    for (let index = 0; index < bytes.length; index += 1) {
      bytes[index] = Math.floor(Math.random() * 256);
    }
  }

  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

/**
 * A plan's benefits are untyped JSON (gap G-27). The UI prints whatever keys exist instead of
 * assuming a schema; the caller decides how booleans read.
 */
export function benefitEntries(
  benefits: Record<string, unknown> | null | undefined,
): { key: string; value: unknown }[] {
  if (!benefits) return [];
  return Object.entries(benefits).map(([key, value]) => ({ key, value }));
}
