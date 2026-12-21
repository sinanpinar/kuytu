"use client";

import { TriangleAlertIcon } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

type Props = {
  error: Error & { digest?: string };
  reset: () => void;
};

/** Route-level error boundary: friendly copy, the server digest as support reference. */
export default function ErrorPage({ error, reset }: Props) {
  return (
    <div className="mx-auto flex w-full max-w-xl flex-col gap-(--density-stack) px-4 py-24 sm:px-6">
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
