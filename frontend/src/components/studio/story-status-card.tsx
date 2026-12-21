import { CircleCheckIcon, CircleIcon } from "lucide-react";
import Link from "next/link";

import { buttonVariants } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import type { StudioStory } from "@/lib/api/studio";
import { formatDate, formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { storyPath } from "@/lib/paths";
import { cn } from "@/lib/utils";

/** Sidebar summary: status, at-a-glance metrics and the pre-publish checklist. */
export function StoryStatusCard({
  story,
  chapterCount,
}: {
  story: StudioStory;
  chapterCount: number;
}) {
  const editable = ["draft", "rejected", "unpublished"].includes(story.status);
  const checklist = [
    { label: t("studio.checklistChapter"), done: chapterCount > 0 },
    { label: t("studio.checklistDescription"), done: Boolean(story.description?.trim()) },
    { label: t("studio.checklistCategory"), done: (story.categories ?? []).length > 0 },
  ];

  return (
    <section
      aria-labelledby="studio-status-title"
      className="flex flex-col gap-(--density-stack) rounded-xl border border-border bg-card p-(--density-inset)"
    >
      <h2 id="studio-status-title" className="font-heading text-sm font-medium">
        {t("studio.summaryTitle")}
      </h2>

      <dl className="grid grid-cols-2 gap-2 text-sm">
        <Metric label={t("studio.summaryChapters")} value={formatNumber(chapterCount)} />
        <Metric label={t("studio.summaryWords")} value={formatNumber(story.word_count)} />
        <Metric
          label={t("studio.categoriesLabel")}
          value={
            (story.categories ?? []).length > 0
              ? (story.categories ?? []).map((category) => category.name).join(", ")
              : t("studio.categoryNone")
          }
        />
        {story.status === "published" ? (
          <>
            <Metric label={t("story.viewsLabel")} value={formatNumber(story.view_count)} />
            <Metric label={t("story.likesLabel")} value={formatNumber(story.like_count)} />
            <Metric label={t("story.favoritesLabel")} value={formatNumber(story.favorite_count)} />
          </>
        ) : null}
      </dl>

      <Separator />

      <p className="text-xs text-muted-foreground">
        {t("studio.lastUpdated")} {formatDate(story.updated_at)}
      </p>

      {story.status === "published" ? (
        <Link
          href={storyPath(story.id, story.title)}
          className={cn(buttonVariants({ variant: "outline", size: "sm" }), "w-fit")}
        >
          {t("studio.viewPublicPage")}
        </Link>
      ) : null}

      {editable ? (
        <div className="flex flex-col gap-2 border-t border-border pt-(--density-gap)">
          <h3 className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
            {t("studio.checklistTitle")}
          </h3>
          <ul className="flex flex-col gap-1.5">
            {checklist.map((item) => (
              <li key={item.label} className="flex items-center gap-2 text-sm">
                {item.done ? (
                  <CircleCheckIcon aria-hidden="true" className="size-4 shrink-0 text-success" />
                ) : (
                  <CircleIcon
                    aria-hidden="true"
                    className="size-4 shrink-0 text-muted-foreground"
                  />
                )}
                <span className={item.done ? "" : "text-muted-foreground"}>{item.label}</span>
                <span className="sr-only">
                  {item.done ? t("studio.checklistReady") : t("studio.checklistTodo")}
                </span>
              </li>
            ))}
          </ul>
          <p className="text-xs text-muted-foreground">{t("studio.checklistNote")}</p>
        </div>
      ) : null}
    </section>
  );
}

function Metric({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex flex-col gap-0.5 rounded-lg bg-muted/50 px-2.5 py-2">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="font-medium tabular-nums">{value}</dd>
    </div>
  );
}
