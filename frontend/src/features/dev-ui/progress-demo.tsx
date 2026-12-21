"use client";

import { Progress, ProgressLabel, ProgressValue } from "@/components/ui/progress";
import { t } from "@/lib/i18n";

/**
 * Progress lives in a client component because the value formatter is a function child, which
 * cannot be passed from a Server Component.
 */
export function ProgressDemo() {
  return (
    <Progress value={60}>
      <ProgressLabel>{t("devUi.sample.progressLabel")}</ProgressLabel>
      <ProgressValue>{() => t("devUi.sample.progressValue")}</ProgressValue>
    </Progress>
  );
}
