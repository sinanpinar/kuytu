import type { Metadata } from "next";

import { PayoutsTable } from "@/components/admin/payouts-table";
import { ReleaseEarningsButton } from "@/components/admin/wallet-adjust-form";
import { Pager } from "@/components/pagination/pager";
import { SelectField } from "@/components/ui/select-field";
import { getAdminPayouts } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { parseSkip } from "@/lib/search-params";
import { noIndexMetadata } from "@/lib/seo";
import { PAYOUT_STATUS, presentStatus } from "@/lib/status";

/** The page size this list asks for; the pager and `parseSkip` must agree on it (ADR-116). */
const PAGE_SIZE = 50;

type Props = {
  searchParams: Promise<{ status?: string; sort?: string; order?: string; skip?: string }>;
};

/**
 * The statuses a payout request can hold, from the map that renders them.
 *
 * The select printed the raw values (`pending`, `paid` …) next to a table of badges, which is the
 * same defect ADR-115 fixed on the order and subscription filters (`ck_payouts_status` allows
 * exactly these five).
 */
const STATUS_OPTIONS = Object.keys(PAYOUT_STATUS);

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("admin.payoutsTitle"), t("admin.payoutsDescription"), "/admin/payouts");
}

export default async function AdminPayoutsPage({ searchParams }: Props) {
  const raw = await searchParams;
  const { status, sort, order } = raw;
  const skip = parseSkip(raw, PAGE_SIZE);
  const token = await readAccessToken();
  const page = token
    ? await getAdminPayouts(token, {
        status: status || undefined,
        sort,
        order,
        skip,
        limit: PAGE_SIZE,
      })
    : { payouts: [], total: null };
  const payouts = page.payouts;

  const pastLastPage = payouts.length === 0 && skip > 0;
  const range =
    page.total === null || payouts.length === 0
      ? null
      : t("admin.rangeLabel")
          .replace("{from}", formatNumber(skip + 1))
          .replace("{to}", formatNumber(skip + payouts.length))
          .replace("{total}", formatNumber(page.total));

  return (
    <section className="flex flex-col gap-(--density-section)">
      <div className="flex flex-col gap-1">
        <h2 className="font-heading text-lg font-medium tracking-tight">
          {t("admin.payoutsTitle")}
        </h2>
        <p className="text-sm text-muted-foreground">{t("admin.payoutsDescription")}</p>
      </div>

      <form method="get" className="flex flex-wrap items-end gap-2">
        {sort ? <input type="hidden" name="sort" value={sort} /> : null}
        {order ? <input type="hidden" name="order" value={order} /> : null}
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
                label: presentStatus(PAYOUT_STATUS, option).label,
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

      <PayoutsTable rows={payouts} />

      {page.total !== null && page.total > 0 ? (
        <Pager
          basePath="/admin/payouts"
          // `sort`/`order` live in the URL (the table writes them), so a page link keeps them.
          query={{ status, sort, order }}
          skip={skip}
          limit={PAGE_SIZE}
          hasNext={skip + payouts.length < page.total}
          total={page.total}
        />
      ) : null}

      <div className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)">
        <h3 className="font-heading text-sm font-medium">{t("admin.releaseTitle")}</h3>
        <p className="text-sm text-muted-foreground">{t("admin.releaseDescription")}</p>
        <ReleaseEarningsButton />
      </div>
    </section>
  );
}
