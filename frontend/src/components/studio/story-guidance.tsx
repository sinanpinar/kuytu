import {
  CircleCheckIcon,
  CircleXIcon,
  ClockIcon,
  EyeOffIcon,
  PenLineIcon,
  TriangleAlertIcon,
} from "lucide-react";

import type { StudioStory } from "@/lib/api/studio";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Tone = "neutral" | "info" | "warning" | "success" | "destructive";

const TONE: Record<Tone, { panel: string; icon: string }> = {
  neutral: { panel: "border-border bg-muted/40", icon: "text-muted-foreground" },
  info: { panel: "border-primary/25 bg-primary/5", icon: "text-primary" },
  warning: { panel: "border-warning/30 bg-warning/5", icon: "text-warning" },
  success: { panel: "border-success/30 bg-success/5", icon: "text-success" },
  destructive: { panel: "border-destructive/30 bg-destructive/5", icon: "text-destructive" },
};

type Guidance = {
  tone: Tone;
  icon: typeof PenLineIcon;
  title: string;
  body: string;
};

function guidanceFor(story: StudioStory, chapterCount: number): Guidance {
  if (story.status === "published") {
    return {
      tone: "success",
      icon: CircleCheckIcon,
      title: t("studio.guidance.publishedTitle"),
      body: t("studio.guidance.publishedBody"),
    };
  }
  if (story.status === "pending_review") {
    return {
      tone: "warning",
      icon: ClockIcon,
      title: t("studio.guidance.pendingTitle"),
      body: t("studio.guidance.pendingBody"),
    };
  }
  if (story.status === "rejected") {
    return {
      tone: "destructive",
      icon: CircleXIcon,
      title: t("studio.guidance.rejectedTitle"),
      body: t("studio.guidance.rejectedBody"),
    };
  }
  if (story.status === "unpublished") {
    return {
      tone: "warning",
      icon: EyeOffIcon,
      title: t("studio.guidance.unpublishedTitle"),
      body: t("studio.guidance.unpublishedBody"),
    };
  }
  if (chapterCount === 0) {
    return {
      tone: "warning",
      icon: TriangleAlertIcon,
      title: t("studio.guidance.draftEmptyTitle"),
      body: t("studio.guidance.draftEmptyBody"),
    };
  }
  return {
    tone: "info",
    icon: PenLineIcon,
    title: t("studio.guidance.draftTitle"),
    body: t("studio.guidance.draftBody"),
  };
}

/** The one thing the author should do next, explained in context for the current status. */
export function StoryGuidance({
  story,
  chapterCount,
}: {
  story: StudioStory;
  chapterCount: number;
}) {
  const guidance = guidanceFor(story, chapterCount);
  const Icon = guidance.icon;
  const tone = TONE[guidance.tone];

  return (
    <section
      aria-labelledby="studio-guidance-title"
      className={cn("flex items-start gap-3 rounded-xl border p-(--density-inset)", tone.panel)}
    >
      <Icon aria-hidden="true" className={cn("mt-0.5 size-5 shrink-0", tone.icon)} />
      <div className="flex min-w-0 flex-col gap-1">
        <h2 id="studio-guidance-title" className="font-heading text-sm font-medium">
          {guidance.title}
        </h2>
        <p className="text-sm text-balance text-muted-foreground">{guidance.body}</p>
        {story.status === "rejected" && story.reject_reason ? (
          <p className="mt-1 rounded-lg bg-background/60 px-3 py-2 text-sm">
            <span className="font-medium">{t("studio.rejectReason")}:</span>{" "}
            <span className="text-muted-foreground">{story.reject_reason}</span>
          </p>
        ) : null}
      </div>
    </section>
  );
}
