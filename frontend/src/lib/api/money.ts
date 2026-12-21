import "server-only";

import { cacheLife, cacheTag } from "next/cache";

import { cachedServerApi, serverApi } from "@/lib/api/server";
import type { components } from "@/lib/api/types";

export type Wallet = components["schemas"]["WalletDto"];
export type CoinTransaction = components["schemas"]["CoinTransactionDto"];
export type Order = components["schemas"]["OrderDto"];
export type Plan = components["schemas"]["SubscriptionPlanDto"];
export type Subscription = components["schemas"]["UserSubscriptionDto"];
export type PaymentProvider = components["schemas"]["PaymentProviderDto"];

/** Personal money reads: never cached, always fetched with the caller's token. */
export async function getWallet(accessToken: string, skip = 0, limit = 20): Promise<Wallet | null> {
  const { data } = await serverApi.GET("/api/v1/wallet", {
    params: { query: { skip, limit } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? null;
}

/**
 * The caller's orders, newest first. The endpoint reports no total, so the orders page reads one
 * row more than it renders to know whether a next page exists (ADR-139). `limit` is capped at the
 * backend's `PAGINATION_MAX_LIMIT` (100 by default).
 */
export async function getOrders(
  accessToken: string,
  options: { skip?: number; limit?: number } = {},
): Promise<Order[]> {
  const { skip = 0, limit = 50 } = options;
  const { data } = await serverApi.GET("/api/v1/orders", {
    params: { query: { skip, limit } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}

export async function getOrder(accessToken: string, orderId: number): Promise<Order | null> {
  const { data } = await serverApi.GET("/api/v1/orders/{order_id}", {
    params: { path: { order_id: orderId } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? null;
}

export async function getMySubscription(accessToken: string): Promise<Subscription | null> {
  const { data } = await serverApi.GET("/api/v1/subscriptions/me", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? null;
}

/** Enabled providers; the backend decides which buttons exist, the UI hardcodes none. */
export async function getPaymentProviders(): Promise<PaymentProvider[]> {
  const { data } = await serverApi.GET("/api/v1/payment-providers", {
    cache: "no-store",
  });

  return data ?? [];
}

/** Plans are public and change rarely, so this is the one cached money read. */
export async function getPlans(): Promise<Plan[]> {
  "use cache";
  cacheLife("hours");
  cacheTag("plans");

  const { data } = await cachedServerApi.GET("/api/v1/subscription-plans", {
    params: { query: { limit: 50 } },
  });

  return (data ?? []).filter((plan) => plan.is_active);
}
