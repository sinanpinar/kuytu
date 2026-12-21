import { CircleCheckIcon, CircleXIcon, ClockIcon, EyeOffIcon, PenLineIcon } from "lucide-react";

import { t } from "@/lib/i18n";

/** Shared presentation for a story status: one source for the badge, icon and copy. */
export const STORY_STATUS_LABEL: Record<string, string> = {
  draft: t("studio.status.draft"),
  pending_review: t("studio.status.pending_review"),
  published: t("studio.status.published"),
  rejected: t("studio.status.rejected"),
  unpublished: t("studio.status.unpublished"),
};

export const STORY_STATUS_BADGE: Record<
  string,
  "default" | "secondary" | "outline" | "destructive"
> = {
  draft: "outline",
  pending_review: "secondary",
  published: "default",
  rejected: "destructive",
  unpublished: "outline",
};

export const STORY_STATUS_ICON: Record<string, typeof PenLineIcon> = {
  draft: PenLineIcon,
  pending_review: ClockIcon,
  published: CircleCheckIcon,
  rejected: CircleXIcon,
  unpublished: EyeOffIcon,
};
