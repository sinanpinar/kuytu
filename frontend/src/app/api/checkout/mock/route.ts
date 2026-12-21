import { createHmac, randomUUID } from "node:crypto";

import { NextResponse } from "next/server";

import { readAccessToken } from "@/lib/auth/session";
import { isSameOrigin } from "@/lib/csrf";
import { clientError } from "@/lib/errors";
import { env, mockPaymentsEnabled } from "@/lib/env";
import { errorResponse } from "@/lib/http/error-response";

/**
 * Development-only stand-in for a payment provider callback.
 *
 * The mock provider has no way to finish a checkout, so `/checkout/mock` posts here: the route
 * checks that the caller owns the order, then signs the documented webhook payload with the
 * shared secret and forwards it to the backend, exactly like a real provider would. It never
 * marks anything paid itself — the order status still comes from the backend.
 */
export async function POST(request: Request) {
  if (!mockPaymentsEnabled) {
    return errorResponse(clientError("NOT_FOUND", 404));
  }
  if (!isSameOrigin(request)) {
    return errorResponse(clientError("CSRF_REJECTED", 403));
  }

  let body: { orderId?: unknown; outcome?: unknown };
  try {
    body = (await request.json()) as typeof body;
  } catch {
    return errorResponse(clientError("VALIDATION_ERROR", 422));
  }

  const orderId = Number(body.orderId);
  const type =
    body.outcome === "failed"
      ? "payment.failed"
      : body.outcome === "paid"
        ? "payment.succeeded"
        : null;

  if (!Number.isFinite(orderId) || orderId <= 0 || type === null) {
    return errorResponse(clientError("VALIDATION_ERROR", 422));
  }

  // Only the owner may simulate a payment for their own order.
  const token = await readAccessToken();
  if (!token) return errorResponse(clientError("UNAUTHORIZED", 401));

  const owned = await fetch(`${env.API_BASE_URL}/api/v1/orders/${orderId}`, {
    headers: { authorization: `Bearer ${token}`, accept: "application/json" },
    cache: "no-store",
  });
  if (owned.status === 401) return errorResponse(clientError("UNAUTHORIZED", 401));
  if (!owned.ok) return errorResponse(clientError("NOT_FOUND", 404));

  const payload = JSON.stringify({
    id: randomUUID(),
    type,
    data: { order_id: orderId, payment_id: `mock-${orderId}-${Date.now()}` },
  });
  const secret = env.WEBHOOK_SECRET ?? "";
  const signature = createHmac("sha256", secret).update(payload).digest("hex");

  const upstream = await fetch(`${env.API_BASE_URL}/api/v1/webhooks/mock`, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "X-Webhook-Signature": signature,
      accept: "application/json",
    },
    body: payload,
    cache: "no-store",
  });

  const text = await upstream.text();
  return new NextResponse(text, {
    status: upstream.status,
    headers: { "content-type": "application/json" },
  });
}
