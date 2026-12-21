"use client";

import { useMounted } from "@/hooks/use-mounted";
import { formatDate, parseApiDate } from "@/lib/format";
import { t } from "@/lib/i18n";

const DAY_MS = 24 * 60 * 60 * 1000;

/**
 * How far the current billing period has run: a thin bar and the days left.
 *
 * Both numbers depend on the wall clock, so they are computed only after hydration (`useMounted`)
 * — the server-rendered HTML carries the two dates and a dash where the count goes, and client
 * and server never disagree (ADR-139). The bar is the same `role="progressbar"` pattern the
 * reader page uses.
 */
export function SubscriptionPeriod({ start, end }: { start: string; end: string }) {
  const mounted = useMounted();
  const startDate = parseApiDate(start);
  const endDate = parseApiDate(end);
  const now = mounted ? new Date() : startDate;

  const total = Math.max(1, endDate.getTime() - startDate.getTime());
  const elapsed = Math.min(total, Math.max(0, now.getTime() - startDate.getTime()));
  const percent = Math.round((elapsed / total) * 100);
  const daysLeft = Math.max(0, Math.ceil((endDate.getTime() - now.getTime()) / DAY_MS));

  const daysLabel = !mounted
    ? "—"
    : daysLeft <= 0
      ? t("money.periodEnded")
      : daysLeft === 1
        ? t("money.periodDayLeft")
        : t("money.periodDaysLeft", { days: daysLeft });

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
        <span>{t("money.periodLabel")}</span>
        <span>{daysLabel}</span>
      </div>
      <div
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percent}
        aria-label={t("money.periodLabel")}
        className="h-1 w-full overflow-hidden rounded-full bg-muted"
      >
        <div
          className="h-full rounded-full bg-primary transition-[width] duration-300"
          style={{ width: `${percent}%` }}
        />
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
        <time dateTime={start}>{formatDate(start)}</time>
        <time dateTime={end}>{formatDate(end)}</time>
      </div>
    </div>
  );
}
