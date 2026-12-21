import { ChevronRightIcon, PenLineIcon, SparklesIcon } from "lucide-react";
import Link from "next/link";

import { StoryActions } from "@/components/studio/story-actions";
import {
  STORY_STATUS_BADGE,
  STORY_STATUS_ICON,
  STORY_STATUS_LABEL,
} from "@/components/studio/story-status";
import { Badge } from "@/components/ui/badge";
import type { StudioStory } from "@/lib/api/studio";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";

/** Title, breadcrumb, status and the primary action bar of the story workspace. */
export function StoryHeader({ story, chapterCount }: { story: StudioStory; chapterCount: number }) {
  const StatusIcon = STORY_STATUS_ICON[story.status] ?? PenLineIcon;

  return (
    <header className="flex flex-col gap-(--density-gap)">
      <nav aria-label="Breadcrumb" className="text-xs text-muted-foreground">
        <ol className="flex min-w-0 flex-wrap items-center gap-1.5">
          <li>
            <Link href="/studio" className="transition-colors hover:text-foreground">
              {t("studio.breadcrumbRoot")}
            </Link>
          </li>
          <li aria-hidden="true">
            <ChevronRightIcon className="size-3" />
          </li>
          <li aria-current="page" className="max-w-64 truncate text-foreground">
            {story.title}
          </li>
        </ol>
      </nav>

      <div className="flex flex-col gap-(--density-stack) lg:flex-row lg:items-start lg:justify-between">
        <div className="flex min-w-0 flex-col gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <h1 className="font-heading text-2xl font-semibold tracking-tight sm:text-3xl">
              {story.title}
            </h1>
            <Badge variant={STORY_STATUS_BADGE[story.status] ?? "outline"}>
              <StatusIcon aria-hidden="true" />
              {STORY_STATUS_LABEL[story.status] ?? story.status}
            </Badge>
            {story.is_ai_generated ? (
              <Badge variant="secondary" title={t("studio.aiReadOnly")}>
                <SparklesIcon aria-hidden="true" />
                {t("studio.aiBadge")}
              </Badge>
            ) : null}
          </div>

          <p className="text-xs text-muted-foreground">
            {t("studio.lastUpdated")} {formatDate(story.updated_at)}
          </p>
        </div>

        <StoryActions storyId={story.id} status={story.status} chapterCount={chapterCount} />
      </div>
    </header>
  );
}
