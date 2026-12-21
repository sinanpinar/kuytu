import type { Metadata } from "next";

import { AutomationConsole } from "@/components/admin/automation-console";
import { OutboxPanel, type OutboxStatusLink } from "@/components/admin/outbox-panel";
import { SelectField } from "@/components/ui/select-field";
import { getAutomationStatus, getOutboxEvents, getServiceAccounts } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

const OUTBOX_STATUSES = ["pending", "processing", "failed", "dead", "delivered"] as const;
const PAGE_SIZE = 50;

type Props = {
  searchParams: Promise<{
    status?: string;
    event_type?: string;
    since?: string;
    until?: string;
    skip?: string;
  }>;
};

/** The console URL for one combination of filters; an empty value is the same as "not set". */
function outboxHref(filters: Record<string, string | number | undefined>): string {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(filters)) {
    if (value === undefined || value === "") continue;
    params.set(key, String(value));
  }
  const query = params.toString();
  return query === "" ? "/admin/automation" : `/admin/automation?${query}`;
}

/** `2026-11-23T10:00` — the shape both the input and the API accept; anything else is dropped. */
function timestamp(raw: string | undefined): string | undefined {
  if (raw === undefined) return undefined;
  const value = raw.trim();
  return /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/.test(value) ? value : undefined;
}

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("admin.automationTitle"),
    t("admin.automationDescription"),
    "/admin/automation",
  );
}

export default async function AdminAutomationPage({ searchParams }: Props) {
  const params = await searchParams;
  const token = await readAccessToken();
  const status = token ? await getAutomationStatus(token) : null;

  const eventTypes = status?.event_types ?? [];
  const statusFilter = OUTBOX_STATUSES.includes(params.status as (typeof OUTBOX_STATUSES)[number])
    ? params.status
    : undefined;
  const eventTypeFilter =
    params.event_type && eventTypes.includes(params.event_type) ? params.event_type : undefined;
  const since = timestamp(params.since);
  const until = timestamp(params.until);
  const parsedSkip = Number.parseInt(params.skip ?? "0", 10);
  const skip = Number.isFinite(parsedSkip) && parsedSkip > 0 ? parsedSkip : 0;

  const outbox = token
    ? await getOutboxEvents(token, {
        status: statusFilter,
        event_type: eventTypeFilter,
        since,
        until,
        skip: skip > 0 ? skip : undefined,
        limit: PAGE_SIZE,
      })
    : { events: [], total: null };
  const accounts = token ? await getServiceAccounts(token) : [];

  const filtered = Boolean(statusFilter || eventTypeFilter || since || until);
  const total = outbox.total ?? outbox.events.length;
  const from = outbox.events.length === 0 ? 0 : skip + 1;
  const to = skip + outbox.events.length;
  const counts = status?.outbox;
  const keep = { event_type: eventTypeFilter, since, until };
  const links: OutboxStatusLink[] = counts
    ? [
        {
          key: "pending",
          href: outboxHref({ ...keep, status: "pending" }),
          label: t("admin.outboxPending"),
          count: counts.pending,
          active: statusFilter === "pending",
        },
        {
          key: "processing",
          href: outboxHref({ ...keep, status: "processing" }),
          label: t("admin.outboxProcessing"),
          count: counts.processing,
          active: statusFilter === "processing",
        },
        {
          key: "failed",
          href: outboxHref({ ...keep, status: "failed" }),
          label: t("admin.outboxFailed"),
          count: counts.failed,
          active: statusFilter === "failed",
        },
        {
          key: "dead",
          href: outboxHref({ ...keep, status: "dead" }),
          label: t("admin.outboxDead24h"),
          count: counts.dead_24h,
          hint:
            counts.dead > 0
              ? t("admin.outboxDeadAllTime").replace("{n}", String(counts.dead))
              : undefined,
          active: statusFilter === "dead",
          tone: "danger",
        },
        {
          key: "delivered",
          href: outboxHref({ ...keep, status: "delivered" }),
          label: t("admin.outboxDelivered24h"),
          count: counts.delivered_24h,
          active: statusFilter === "delivered",
        },
      ]
    : [];

  return (
    <section className="flex flex-col gap-(--density-gap)">
      <div className="flex flex-col gap-1">
        <h2 className="font-heading text-lg font-medium tracking-tight">
          {t("admin.automationTitle")}
        </h2>
        <p className="text-sm text-muted-foreground">{t("admin.automationDescription")}</p>
      </div>

      {status ? (
        <>
          <AutomationConsole status={status} accounts={accounts} />

          <form method="get" className="flex flex-wrap items-end gap-2">
            <label className="flex flex-col gap-1 text-xs text-muted-foreground">
              {t("admin.outboxFilterStatus")}
              <SelectField
                name="status"
                defaultValue={statusFilter ?? ""}
                placeholder={t("admin.outboxFilterAll")}
                className="h-8 px-2"
                options={[
                  { value: "", label: t("admin.outboxFilterAll") },
                  ...OUTBOX_STATUSES.map((value) => ({ value, label: value })),
                ]}
              />
            </label>
            <label className="flex flex-col gap-1 text-xs text-muted-foreground">
              {t("admin.outboxFilterEventType")}
              <SelectField
                name="event_type"
                defaultValue={eventTypeFilter ?? ""}
                placeholder={t("admin.outboxFilterAll")}
                className="h-8 px-2"
                options={[
                  { value: "", label: t("admin.outboxFilterAll") },
                  ...eventTypes.map((value) => ({ value, label: value })),
                ]}
              />
            </label>
            <label className="flex flex-col gap-1 text-xs text-muted-foreground">
              {t("admin.outboxFilterSince")}
              <input
                type="datetime-local"
                name="since"
                defaultValue={since ?? ""}
                className="h-8 rounded-lg border border-border bg-background px-2 text-sm text-foreground"
              />
            </label>
            <label className="flex flex-col gap-1 text-xs text-muted-foreground">
              {t("admin.outboxFilterUntil")}
              <input
                type="datetime-local"
                name="until"
                defaultValue={until ?? ""}
                className="h-8 rounded-lg border border-border bg-background px-2 text-sm text-foreground"
              />
            </label>
            <button
              type="submit"
              className="h-8 rounded-lg border border-border bg-background px-3 text-sm font-medium hover:bg-muted/60"
            >
              {t("admin.outboxFilterApply")}
            </button>
          </form>

          <OutboxPanel
            events={outbox.events}
            links={links}
            oldestPendingAt={counts?.oldest_pending_at ?? null}
            filtered={filtered}
            pagination={{
              from,
              to,
              total,
              prevHref:
                skip > 0
                  ? outboxHref({
                      ...keep,
                      status: statusFilter,
                      skip: Math.max(0, skip - PAGE_SIZE) || undefined,
                    })
                  : null,
              nextHref:
                to < total
                  ? outboxHref({ ...keep, status: statusFilter, skip: skip + PAGE_SIZE })
                  : null,
            }}
          />
        </>
      ) : (
        <p className="text-sm text-muted-foreground">{t("admin.noDecisions")}</p>
      )}
    </section>
  );
}
