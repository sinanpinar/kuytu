import "server-only";

import { serverApi } from "@/lib/api/server";
import type { components } from "@/lib/api/types";

export type AdminOrder = components["schemas"]["OrderDto"];
export type AdminSubscription = components["schemas"]["UserSubscriptionDto"];
export type AdminPlan = components["schemas"]["SubscriptionPlanDto"];
export type AdPlacement = components["schemas"]["AdPlacementDto"];
export type AdCampaign = components["schemas"]["AdCampaignDto"];
export type AdminPayout = components["schemas"]["PayoutRequestDto"];
export type AuditEntry = components["schemas"]["AuditLogDto"];
export type AutomationStatus = components["schemas"]["AutomationStatusDto"];
export type OutboxEvent = components["schemas"]["OutboxEventDto"];

/** The filters the outbox list accepts; every one of them is applied by the API, not the UI. */
export type OutboxFilters = {
  status?: string;
  event_type?: string;
  since?: string;
  until?: string;
  skip?: number;
  limit?: number;
};
export type ServiceAccount = components["schemas"]["ServiceAccountDto"];
export type AdminIntegrationSettings = components["schemas"]["IntegrationDto"];
export type AdminAppSetting = components["schemas"]["SettingEntryDto"];
export type AdminAppSettings = components["schemas"]["SettingsResponse"];
export type AdminUser = components["schemas"]["UserAdminDto"];

/** Integration settings are admin-only and never use a frontend cache. */
export async function getAdminIntegrations(
  accessToken: string,
): Promise<AdminIntegrationSettings[]> {
  const { data } = await serverApi.GET("/api/v1/admin/integrations", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}

/** Platform settings (business rules, limits, SMTP, rate limits); never cached. */
export async function getAdminAppSettings(accessToken: string): Promise<AdminAppSettings> {
  const { data } = await serverApi.GET("/api/v1/admin/settings", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? { settings: [] };
}

/** One page of orders plus the number the same filters match (ADR-115). */
export type AdminOrdersPage = {
  orders: AdminOrder[];
  total: number | null;
};

export async function getAdminOrders(
  accessToken: string,
  query: {
    status?: string;
    orderType?: string;
    paymentFlag?: string;
    sort?: string;
    order?: string;
    skip?: number;
    limit?: number;
  } = {},
): Promise<AdminOrdersPage> {
  const { data, response } = await serverApi.GET("/api/v1/admin/orders", {
    params: {
      query: {
        status: query.status,
        order_type: query.orderType as never,
        payment_flag: query.paymentFlag as never,
        sort: query.sort,
        order: query.order,
        skip: query.skip ?? 0,
        limit: query.limit ?? 50,
      },
    },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return { orders: data ?? [], total: totalCount(response) };
}

/** One page of subscriptions plus the number the same filters match (ADR-115). */
export type AdminSubscriptionsPage = {
  subscriptions: AdminSubscription[];
  total: number | null;
};

export async function getAdminSubscriptions(
  accessToken: string,
  query: { status?: string; skip?: number; limit?: number } = {},
): Promise<AdminSubscriptionsPage> {
  const { data, response } = await serverApi.GET("/api/v1/admin/subscriptions", {
    params: {
      query: {
        status: query.status,
        skip: query.skip ?? 0,
        limit: query.limit ?? 50,
      },
    },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return { subscriptions: data ?? [], total: totalCount(response) };
}

/** One page of plans plus the number the API holds (ADR-116). */
export type AdminPlansPage = {
  plans: AdminPlan[];
  total: number | null;
};

export async function getAdminPlans(
  accessToken: string,
  query: { skip?: number; limit?: number } = {},
): Promise<AdminPlansPage> {
  const { data, response } = await serverApi.GET("/api/v1/admin/subscription-plans", {
    params: { query: { skip: query.skip ?? 0, limit: query.limit ?? 50 } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return { plans: data ?? [], total: totalCount(response) };
}

export async function getAdPlacements(accessToken: string): Promise<AdPlacement[]> {
  const { data } = await serverApi.GET("/api/v1/admin/ad-placements", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}

/** One page of campaigns plus the number the same filter matches (ADR-116). */
export type AdCampaignsPage = {
  campaigns: AdCampaign[];
  total: number | null;
};

export async function getAdCampaigns(
  accessToken: string,
  query: { placementId?: number; skip?: number; limit?: number } = {},
): Promise<AdCampaignsPage> {
  const { data, response } = await serverApi.GET("/api/v1/admin/ad-campaigns", {
    params: {
      query: {
        placement_id: query.placementId,
        skip: query.skip ?? 0,
        limit: query.limit ?? 50,
      },
    },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return { campaigns: data ?? [], total: totalCount(response) };
}

/** One page of payouts plus the number the same filter matches (ADR-116). */
export type AdminPayoutsPage = {
  payouts: AdminPayout[];
  total: number | null;
};

export async function getAdminPayouts(
  accessToken: string,
  query: {
    status?: string;
    sort?: string;
    order?: string;
    skip?: number;
    limit?: number;
  } = {},
): Promise<AdminPayoutsPage> {
  const { data, response } = await serverApi.GET("/api/v1/admin/payout-requests", {
    params: {
      query: {
        status: query.status,
        sort: query.sort,
        order: query.order,
        skip: query.skip ?? 0,
        limit: query.limit ?? 50,
      },
    },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return { payouts: data ?? [], total: totalCount(response) };
}

/** One page of audit entries plus the number the same filter matches (ADR-116). */
export type AuditLogPage = {
  entries: AuditEntry[];
  total: number | null;
};

export async function getAuditLog(
  accessToken: string,
  query: {
    action?: string;
    targetType?: string;
    sort?: string;
    order?: string;
    skip?: number;
    limit?: number;
  } = {},
): Promise<AuditLogPage> {
  const { data, response } = await serverApi.GET("/api/v1/admin/audit-log", {
    params: {
      query: {
        action: query.action,
        target_type: query.targetType,
        sort: query.sort,
        order: query.order,
        skip: query.skip ?? 0,
        limit: query.limit ?? 50,
      },
    },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return { entries: data ?? [], total: totalCount(response) };
}

/**
 * The number of matches behind a page, read from `X-Total-Count` (ADR-114/ADR-115).
 *
 * `null` means the header was absent, and a page must then claim no total rather than invent one.
 */
function totalCount(response: Response): number | null {
  const header = response.headers.get("x-total-count");
  const parsed = header === null ? Number.NaN : Number.parseInt(header, 10);
  return Number.isFinite(parsed) ? parsed : null;
}

/** Account directory. `total` comes from the `X-Total-Count` header (null when absent). */
export type AdminUsersPage = {
  users: AdminUser[];
  total: number | null;
};

export async function getAdminUsers(
  accessToken: string,
  query: { q?: string; role?: string; status?: string; sort?: string; order?: string },
): Promise<AdminUsersPage> {
  const { data, response } = await serverApi.GET("/api/v1/admin/users", {
    params: { query: { ...query, limit: 50 } as never },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return { users: data ?? [], total: totalCount(response) };
}

/** One account with its sanctioned state; `null` means the id does not exist. */
export async function getAdminUser(accessToken: string, userId: number): Promise<AdminUser | null> {
  const { data, response } = await serverApi.GET("/api/v1/admin/users/{user_id}", {
    params: { path: { user_id: userId } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  if (response.status === 404) return null;
  return data ?? null;
}

export async function getAutomationStatus(accessToken: string): Promise<AutomationStatus | null> {
  const { data } = await serverApi.GET("/api/v1/admin/automation/status", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? null;
}

export async function getOutboxEvents(
  accessToken: string,
  filters: OutboxFilters = {},
): Promise<{ events: OutboxEvent[]; total: number | null }> {
  const { data, response } = await serverApi.GET("/api/v1/admin/outbox", {
    params: { query: { ...filters, limit: filters.limit ?? 50 } as never },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  // The body is a plain list; the total before `skip`/`limit` arrives in the header, like the
  // catalogue and taxonomy lists.
  const header = response.headers.get("x-total-count");
  const parsed = header === null ? Number.NaN : Number.parseInt(header, 10);
  return { events: data ?? [], total: Number.isFinite(parsed) ? parsed : null };
}

export async function getServiceAccounts(accessToken: string): Promise<ServiceAccount[]> {
  const { data } = await serverApi.GET("/api/v1/admin/service-accounts", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}

export type AdminCategory = components["schemas"]["CategoryAdminDto"];
export type AdminTag = components["schemas"]["TagAdminDto"];

/** All categories (inactive included) with their published-story counts; never cached. */
export async function getAdminCategories(
  accessToken: string,
  query: { sort?: string; order?: string },
): Promise<{ rows: AdminCategory[]; total: number | null }> {
  const { data, response } = await serverApi.GET("/api/v1/admin/categories", {
    params: { query: { ...query, limit: 100 } as never },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  const header = response.headers.get("x-total-count");
  const parsed = header === null ? Number.NaN : Number.parseInt(header, 10);
  return { rows: data ?? [], total: Number.isFinite(parsed) ? parsed : null };
}

/** All tags (inactive included) with their published-story counts; never cached. */
export async function getAdminTags(
  accessToken: string,
  query: { sort?: string; order?: string },
): Promise<{ rows: AdminTag[]; total: number | null }> {
  const { data, response } = await serverApi.GET("/api/v1/admin/tags", {
    params: { query: { ...query, limit: 100 } as never },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  const header = response.headers.get("x-total-count");
  const parsed = header === null ? Number.NaN : Number.parseInt(header, 10);
  return { rows: data ?? [], total: Number.isFinite(parsed) ? parsed : null };
}
