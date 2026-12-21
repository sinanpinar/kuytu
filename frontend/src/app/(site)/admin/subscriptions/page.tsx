import type { Metadata } from "next";

import { Pager } from "@/components/pagination/pager";
import { StatusBadge } from "@/components/ui/status-badge";
import { SelectField } from "@/components/ui/select-field";
import { getAdminSubscriptions } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { formatDate, formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { parseSkip } from "@/lib/search-params";
import { noIndexMetadata } from "@/lib/seo";
import { SUBSCRIPTION_STATUS, presentStatus } from "@/lib/status";

/** The page size this list asks for; the pager and `parseSkip` must agree on it (ADR-115). */
const PAGE_SIZE = 50;

type Props = { searchParams: Promise<{ status?: string; skip?: string }> };

/**
 * The statuses a subscription can hold, taken from the map that renders them.
 *
 * The select used to print raw enum values (`past_due`), so the filter read like a database dump
 * next to a table that showed "Past due" (ADR-115).
 */
const STATUS_OPTIONS = Object.keys(SUBSCRIPTION_STATUS);

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("admin.subscriptionsTitle"),
    t("admin.subscriptionsDescription"),
    "/admin/subscriptions",
  );
}

export default async function AdminSubscriptionsPage({ searchParams }: Props) {
  const raw = await searchParams;
  const { status } = raw;
  const skip = parseSkip(raw, PAGE_SIZE);
  const token = await readAccessToken();
  const page = token
    ? await getAdminSubscriptions(token, {
        status: status || undefined,
        skip,
        limit: PAGE_SIZE,
      })
    : { subscriptions: [], total: null };
  const subscriptions = page.subscriptions;

  const pastLastPage = subscriptions.length === 0 && skip > 0;
  // Only a page with rows has a range: an empty page past the end would otherwise read "51–50 of 3".
  const range =
    page.total === null || subscriptions.length === 0
      ? null
      : t("admin.rangeLabel")
          .replace("{from}", formatNumber(skip + 1))
          .replace("{to}", formatNumber(skip + subscriptions.length))
          .replace("{total}", formatNumber(page.total));

  return (
    <section className="flex flex-col gap-(--density-gap)">
      <div className="flex flex-col gap-1">
        <h2 className="font-heading text-lg font-medium tracking-tight">
          {t("admin.subscriptionsTitle")}
        </h2>
        <p className="text-sm text-muted-foreground">{t("admin.subscriptionsDescription")}</p>
      </div>

      <form method="get" className="flex flex-wrap items-end gap-2">
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          {t("moderation.status")}
          <SelectField
            name="status"
            defaultValue={status ?? ""}
            placeholder={t("moderation.allStatuses")}
            className="px-2"
            options={[
              { value: "", label: t("moderation.allStatuses") },
              ...STATUS_OPTIONS.map((option) => ({
                value: option,
                label: presentStatus(SUBSCRIPTION_STATUS, option).label,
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

      {subscriptions.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          {pastLastPage ? t("pagination.pastLastPage") : t("studio.requestsEmpty")}
        </p>
      ) : (
        <ul className="divide-y divide-border rounded-xl border border-border">
          {subscriptions.map((subscription) => (
            <li
              key={subscription.id}
              className="flex flex-wrap items-center justify-between gap-2 px-(--density-inset) py-(--density-gap)"
            >
              <span className="flex flex-wrap items-center gap-2 text-sm">
                <span className="font-mono text-xs text-muted-foreground">#{subscription.id}</span>
                <span>#{subscription.user_id}</span>
                <StatusBadge value={subscription.status} map={SUBSCRIPTION_STATUS} />
                {subscription.plan ? <span>{subscription.plan.name}</span> : null}
                {subscription.cancel_at_period_end ? (
                  <span className="text-xs text-muted-foreground">
                    {t("money.cancelAtPeriodEnd")}
                  </span>
                ) : null}
              </span>
              <span className="text-xs text-muted-foreground">
                {t("money.periodEnds")}: {formatDate(subscription.current_period_end)}
              </span>
            </li>
          ))}
        </ul>
      )}

      {page.total !== null && page.total > 0 ? (
        <Pager
          basePath="/admin/subscriptions"
          query={{ status }}
          skip={skip}
          limit={PAGE_SIZE}
          hasNext={skip + subscriptions.length < page.total}
          total={page.total}
        />
      ) : null}
    </section>
  );
}
