import type { Metadata } from "next";
import Link from "next/link";

import { AuditTable } from "@/components/admin/audit-table";
import { Pager } from "@/components/pagination/pager";
import { SelectField } from "@/components/ui/select-field";
import { getAuditLog } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { auditActionLabel, auditTargetLabel } from "@/lib/audit-labels";
import { AUDIT_ACTIONS, AUDIT_TARGET_TYPES } from "@/lib/audit-vocabulary";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { buildQueryString, parseSkip } from "@/lib/search-params";
import { noIndexMetadata } from "@/lib/seo";

/** The page size this list asks for; the pager and `parseSkip` must agree on it (ADR-116). */
const PAGE_SIZE = 50;

type Props = {
  searchParams: Promise<{
    action?: string;
    target_type?: string;
    sort?: string;
    order?: string;
    skip?: string;
  }>;
};

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("admin.auditTitle"), t("admin.auditDescription"), "/admin");
}

export default async function AdminAuditPage({ searchParams }: Props) {
  const raw = await searchParams;
  const { action, target_type: targetType, sort, order } = raw;
  const skip = parseSkip(raw, PAGE_SIZE);
  const token = await readAccessToken();
  const page = token
    ? await getAuditLog(token, { action, targetType, sort, order, skip, limit: PAGE_SIZE })
    : { entries: [], total: null };
  const entries = page.entries;

  // Filters are links, never local state (ADR-113): a filtered view is shareable and the back
  // button works. Each toggle is the current query minus the value being switched off.
  const href = (overrides: Record<string, string | undefined>) =>
    `/admin${buildQueryString({ action, target_type: targetType, sort, order, ...overrides })}`;

  const applied = [
    action
      ? { key: "action", label: auditActionLabel(action), href: href({ action: undefined }) }
      : null,
    targetType
      ? {
          key: "target",
          label: auditTargetLabel(targetType),
          href: href({ target_type: undefined }),
        }
      : null,
  ].filter((entry): entry is { key: string; label: string; href: string } => entry !== null);
  const filtersActive = applied.length > 0;

  const pastLastPage = entries.length === 0 && skip > 0;
  const range =
    page.total === null || entries.length === 0
      ? null
      : t("admin.rangeLabel")
          .replace("{from}", formatNumber(skip + 1))
          .replace("{to}", formatNumber(skip + entries.length))
          .replace("{total}", formatNumber(page.total));

  return (
    <section className="flex flex-col gap-(--density-gap)">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h2 className="font-heading text-lg font-medium tracking-tight">
            {t("admin.auditTitle")}
          </h2>
          <p className="text-sm text-muted-foreground">{t("admin.auditDescription")}</p>
        </div>
        {filtersActive ? (
          <Link
            href="/admin"
            className="text-xs text-primary underline underline-offset-4 hover:text-primary/80"
          >
            {t("admin.auditClearFilters")}
          </Link>
        ) : null}
      </div>

      {/*
        A plain GET form: the two filters are its only controls, and `sort`/`order` ride along as
        hidden inputs so submitting never silently drops the ordering the table was clicked into.
      */}
      <form method="get" className="flex flex-wrap items-end gap-2">
        {sort ? <input type="hidden" name="sort" value={sort} /> : null}
        {order ? <input type="hidden" name="order" value={order} /> : null}
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          {t("admin.auditActionFilter")}
          <SelectField
            name="action"
            defaultValue={action ?? ""}
            placeholder={t("admin.auditAllActions")}
            className="px-2"
            options={[
              { value: "", label: t("admin.auditAllActions") },
              ...AUDIT_ACTIONS.map((value) => ({ value, label: auditActionLabel(value) })),
            ]}
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          {t("admin.auditTargetFilter")}
          <SelectField
            name="target_type"
            defaultValue={targetType ?? ""}
            placeholder={t("admin.auditAllTargets")}
            className="px-2"
            options={[
              { value: "", label: t("admin.auditAllTargets") },
              ...AUDIT_TARGET_TYPES.map((value) => ({ value, label: auditTargetLabel(value) })),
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

      {filtersActive ? (
        <div className="flex flex-wrap items-center gap-2 rounded-lg bg-muted/50 px-2.5 py-2 text-xs">
          <span className="text-muted-foreground">{t("admin.auditFiltersActive")}:</span>
          {applied.map((filter) => (
            <Link
              key={filter.key}
              href={filter.href}
              // Without the suffix the pill and the option that applied it share an accessible name.
              aria-label={`${t("admin.auditRemoveFilter")}: ${filter.label}`}
              className="inline-flex items-center gap-1 rounded-full border border-border bg-background px-2 py-0.5 text-foreground transition-colors hover:bg-muted"
            >
              {filter.label}
              <span aria-hidden="true">×</span>
            </Link>
          ))}
          <Link
            href="/admin"
            className="font-medium text-primary underline underline-offset-4 hover:text-primary/80"
          >
            {t("admin.auditClearFilters")}
          </Link>
        </div>
      ) : null}

      {range ? <p className="text-xs text-muted-foreground tabular-nums">{range}</p> : null}

      {pastLastPage ? (
        <p className="text-sm text-muted-foreground">{t("pagination.pastLastPage")}</p>
      ) : null}

      {entries.length === 0 && filtersActive && !pastLastPage ? (
        <p className="text-sm text-muted-foreground">{t("admin.auditFilteredEmpty")}</p>
      ) : (
        <AuditTable rows={entries} />
      )}

      {page.total !== null && page.total > 0 ? (
        <Pager
          basePath="/admin"
          // Every page link keeps the filters and the sort; dropping either re-scopes the list.
          query={{ action, target_type: targetType, sort, order }}
          skip={skip}
          limit={PAGE_SIZE}
          hasNext={skip + entries.length < page.total}
          total={page.total}
        />
      ) : null}
    </section>
  );
}
