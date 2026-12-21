"use client";

import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

/** Proves the single toast mount point in the root layout is wired up. */
export function ToastDemo() {
  return (
    <Button variant="secondary" onClick={() => toast(t("devUi.sample.toast"))}>
      {t("devUi.sample.toastTrigger")}
    </Button>
  );
}
