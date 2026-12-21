"use client";

import { TriangleAlertIcon } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

type Props = {
  error: Error & { digest?: string };
  reset: () => void;
};

/** Shared error boundary for a route group: same copy and retry behaviour everywhere. */
export function RouteError({ error, reset }: Props) {
  return (
    <div className="mx-auto flex w-full max-w-xl flex-col gap-(--density-stack) py-(--density-section)">
      <Alert variant="destructive">
        <TriangleAlertIcon aria-hidden="true" />
        <AlertTitle>{t("error.title")}</AlertTitle>
        <AlertDescription>{t("error.description")}</AlertDescription>
      </Alert>
      {error.digest ? (
        <p className="text-xs text-muted-foreground">
          {t("error.reference")}: <code className="font-mono">{error.digest}</code>
        </p>
      ) : null}
      <Button className="w-fit" onClick={reset}>
        {t("error.retry")}
      </Button>
    </div>
  );
}
