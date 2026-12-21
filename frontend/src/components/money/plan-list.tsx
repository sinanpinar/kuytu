import { CheckIcon, MinusIcon } from "lucide-react";

import { SubscribeForm } from "@/components/money/subscribe-form";
import type { Plan } from "@/lib/api/money";
import { formatCoins } from "@/lib/format";
import { t } from "@/lib/i18n";
import { benefitEntries } from "@/lib/money";

/** Plan cards. Benefits are untyped JSON (gap G-27), so the keys are printed as they come. */
export function PlanList({ plans, balance }: { plans: Plan[]; balance: number }) {
  if (plans.length === 0) {
    return <p className="text-sm text-muted-foreground">{t("money.plansEmpty")}</p>;
  }

  return (
    <ul className="grid gap-(--density-gap) sm:grid-cols-2 lg:grid-cols-3">
      {plans.map((plan) => (
        <li
          key={plan.id}
          className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)"
        >
          <div className="flex flex-col gap-1">
            <h3 className="font-heading text-base font-medium">{plan.name}</h3>
            {plan.description ? (
              <p className="text-xs text-muted-foreground">{plan.description}</p>
            ) : null}
          </div>

          <p className="font-heading text-xl">{formatCoins(plan.price)}</p>
          <p className="text-xs text-muted-foreground">
            {plan.duration_days} {t("money.planDays")}
          </p>

          {benefitEntries(plan.benefits).length > 0 ? (
            <dl className="flex flex-col gap-1 text-xs">
              {benefitEntries(plan.benefits).map(({ key, value }) => (
                <div key={key} className="flex items-center gap-2">
                  {value === true ? (
                    <CheckIcon aria-hidden="true" className="size-3 text-success" />
                  ) : value === false ? (
                    <MinusIcon aria-hidden="true" className="size-3 text-muted-foreground" />
                  ) : null}
                  <dt className="capitalize">{key.replace(/_/g, " ")}</dt>
                  <dd className="text-muted-foreground">
                    {typeof value === "boolean"
                      ? value
                        ? t("money.benefitIncluded")
                        : t("money.benefitExcluded")
                      : String(value)}
                  </dd>
                </div>
              ))}
            </dl>
          ) : null}

          <SubscribeForm
            planId={plan.id}
            coinPrice={plan.price}
            durationDays={plan.duration_days}
            balance={balance}
          />
        </li>
      ))}
    </ul>
  );
}
