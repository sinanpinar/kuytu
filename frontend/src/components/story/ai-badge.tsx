"use client";

import { SparklesIcon } from "lucide-react";

import { Badge } from "@/components/ui/badge";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/**
 * Read-only "this text was generated with AI" marker.
 *
 * It is a disclosure, not a warning: readers decide for themselves, so the badge is quiet
 * (outline variant, small) and always carries the full sentence in its accessible name. The
 * backend owns the flag — a manual story can never claim it and an AI job always sets it.
 */
export function AiBadge({ className }: { className?: string }) {
  return (
    <Badge
      variant="outline"
      className={cn(
        "w-fit gap-1 border-primary/30 bg-primary/5 text-[11px] font-medium text-primary",
        className,
      )}
      title={t("story.aiBadgeDescription")}
    >
      <SparklesIcon aria-hidden="true" className="size-3" />
      <span aria-hidden="true">{t("story.aiBadge")}</span>
      <span className="sr-only">{t("story.aiBadgeDescription")}</span>
    </Badge>
  );
}
