import type { Metadata } from "next";

import { PlanForm, PlanToggle } from "@/components/admin/plan-form";
import { Pager } from "@/components/pagination/pager";
import { Badge } from "@/components/ui/badge";
import { getAdminPlans } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { formatCoins, formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { parseSkip } from "@/lib/search-params";
import { noIndexMetadata } from "@/lib/seo";

/** The page size this list asks for; the pager and `parseSkip` must agree on it (ADR-116). */
const PAGE_SIZE = 50;

type Props = { searchParams: Promise<{ skip?: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("admin.plansTitle"), t("admin.plansDescription"), "/admin/plans");
}

export default async function AdminPlansPage({ searchParams }: Props) {
  const raw = await searchParams;
  const skip = parseSkip(raw, PAGE_SIZE);
  const token = await readAccessToken();
  const page = token
    ? await getAdminPlans(token, { skip, limit: PAGE_SIZE })
    : { plans: [], total: null };
  const plans = page.plans;

  const pastLastPage = plans.length === 0 && skip > 0;
  const range =
    page.total === null || plans.length === 0
      ? null
      : t("admin.rangeLabel")
          .replace("{from}", formatNumber(skip + 1))
          .replace("{to}", formatNumber(skip + plans.length))
          .replace("{total}", formatNumber(page.total));

  return (
    <section className="flex flex-col gap-(--density-gap)">
      <div className="flex flex-col gap-1">
        <h2 className="font-heading text-lg font-medium tracking-tight">{t("admin.plansTitle")}</h2>
        <p className="text-sm text-muted-foreground">{t("admin.plansDescription")}</p>
      </div>

      {range ? <p className="text-xs text-muted-foreground tabular-nums">{range}</p> : null}

      {plans.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          {pastLastPage ? t("pagination.pastLastPage") : t("money.plansEmpty")}
        </p>
      ) : (
        <ul className="divide-y divide-border rounded-xl border border-border">
          {plans.map((plan) => (
            <li
              key={plan.id}
              className="flex flex-wrap items-center justify-between gap-2 px-(--density-inset) py-(--density-gap)"
            >
              <span className="flex flex-wrap items-center gap-2 text-sm">
                <span className="font-mono text-xs text-muted-foreground">#{plan.id}</span>
                <span className="font-medium">{plan.name}</span>
                <span className="font-mono">{formatCoins(plan.price)}</span>
                <span className="text-xs text-muted-foreground">
                  {plan.duration_days} {t("money.planDays")}
                </span>
                <Badge variant={plan.is_active ? "default" : "outline"}>
                  {plan.is_active ? t("admin.active") : t("admin.deactivate")}
                </Badge>
              </span>
              <PlanToggle planId={plan.id} isActive={plan.is_active} />
            </li>
          ))}
        </ul>
      )}

      {page.total !== null && page.total > 0 ? (
        <Pager
          basePath="/admin/plans"
          query={{}}
          skip={skip}
          limit={PAGE_SIZE}
          hasNext={skip + plans.length < page.total}
          total={page.total}
        />
      ) : null}

      <div className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)">
        <h3 className="font-heading text-sm font-medium">{t("admin.planCreate")}</h3>
        <PlanForm />
      </div>
    </section>
  );
}
