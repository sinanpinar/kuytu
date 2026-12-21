import { InboxIcon, Loader2Icon, TriangleAlertIcon } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Skeleton } from "@/components/ui/skeleton";
import { t } from "@/lib/i18n";

/**
 * The three list states every screen must ship: skeleton while loading, a real empty state,
 * and a friendly error. Shown side by side so their hierarchy can be compared in one look.
 */
export function StateExamples() {
  return (
    <section className="flex flex-col gap-(--density-gap)">
      <h2 className="font-heading text-lg font-medium tracking-tight">
        {t("devUi.sections.states")}
      </h2>
      <div className="grid gap-(--density-gap) md:grid-cols-3">
        <div
          aria-busy="true"
          aria-live="polite"
          className="flex flex-col gap-3 rounded-lg border border-border bg-card p-3"
        >
          <p className="flex items-center gap-2 text-xs text-muted-foreground">
            <Loader2Icon aria-hidden="true" className="size-3 animate-spin" />
            {t("devUi.sample.loadingLabel")}
          </p>
          <Skeleton className="h-4 w-3/4" />
          <Skeleton className="h-4 w-full" />
          <Skeleton className="h-4 w-2/3" />
        </div>

        <Empty className="border border-dashed">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <InboxIcon aria-hidden="true" />
            </EmptyMedia>
            <EmptyTitle>{t("devUi.sample.emptyTitle")}</EmptyTitle>
            <EmptyDescription>{t("devUi.sample.emptyDescription")}</EmptyDescription>
          </EmptyHeader>
        </Empty>

        <Alert variant="destructive">
          <TriangleAlertIcon aria-hidden="true" />
          <AlertTitle>{t("devUi.sample.errorTitle")}</AlertTitle>
          <AlertDescription>{t("devUi.sample.errorDescription")}</AlertDescription>
        </Alert>
      </div>
    </section>
  );
}
