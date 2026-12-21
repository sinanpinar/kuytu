import { TriangleAlertIcon } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { t } from "@/lib/i18n";

type Props = {
  failure: { message: string; retryAfter?: number } | null;
  countdown?: { active: boolean; seconds: number };
};

/** Form-level failure: English copy by code, plus the rate-limit countdown when relevant. */
export function FormFailure({ failure, countdown }: Props) {
  if (!failure) return null;

  return (
    <Alert variant="destructive">
      <TriangleAlertIcon aria-hidden="true" />
      <AlertTitle>{failure.message}</AlertTitle>
      {failure.retryAfter && countdown?.active ? (
        <AlertDescription>
          {t("auth.rateLimited")} {countdown.seconds}
          {t("auth.seconds")}
        </AlertDescription>
      ) : null}
    </Alert>
  );
}
