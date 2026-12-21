import type { ReactNode } from "react";

import { Badge } from "@/components/ui/badge";
import { presentStatus, type StatusMap, type StatusTone } from "@/lib/status";
import { cn } from "@/lib/utils";

const TONE_CLASS: Record<StatusTone, string> = {
  neutral: "border-border text-foreground",
  info: "border-transparent bg-secondary text-secondary-foreground",
  success: "border-transparent bg-success/10 text-success",
  warning: "border-transparent bg-warning/10 text-warning",
  danger: "",
  muted: "border-border text-muted-foreground",
};

/** Renders an API status through its domain map; the label is never a raw enum. */
export function StatusBadge({
  value,
  map,
  icon,
  className,
}: {
  value: string;
  map: StatusMap;
  icon?: ReactNode;
  className?: string;
}) {
  const status = presentStatus(map, value);

  return (
    <Badge
      variant={status.tone === "danger" ? "destructive" : "outline"}
      className={cn(TONE_CLASS[status.tone], className)}
    >
      {icon}
      {status.label}
    </Badge>
  );
}
