import { ClockIcon, EyeIcon, HeartIcon } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { AiBadge } from "@/components/story/ai-badge";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import type { StoryListItem } from "@/lib/api/catalog";
import { formatCompactNumber, formatNumber, formatWordCount, readingMinutes } from "@/lib/format";
import { t } from "@/lib/i18n";
import { categoryPath, storyPath, tagPath } from "@/lib/seo";
import { cn } from "@/lib/utils";

type Props = {
  story: StoryListItem;
  /** 1–3 on the home rails, so "Most read" reads as a ranking rather than an unordered grid. */
  rank?: number;
};

/** Categories show in full (at most three); tags are capped so the meta line stays readable. */
const MAX_VISIBLE_TAGS = 3;

/**
 * One story in a list. Text first, as the design system asks: taxonomy tells the reader what the
 * story is about (and why a search matched), then the title, the opening lines and a quiet meta
 * line carrying what a reader chooses by — reads, likes, reading time and length (ADR-136).
 *
 * The whole card reacts to hover so the link target is obvious without painting the card in a
 * second colour.
 */
export function StoryCard({ story, rank }: Props) {
  const categories = story.categories ?? [];
  const tags = story.tags ?? [];
  const visibleTags = tags.slice(0, MAX_VISIBLE_TAGS);
  const hiddenTags = tags.length - visibleTags.length;
  const minutes = readingMinutes(story.word_count);

  return (
    <Card className="group relative h-full transition-[box-shadow,--tw-ring-color] duration-200 hover:shadow-lg hover:shadow-primary/5 hover:ring-primary/40 focus-within:ring-primary/40">
      {story.cover_url ? (
        <div className="relative aspect-video w-full overflow-hidden border-b border-border bg-muted">
          {/* Covers are optional and hosted anywhere, so this stays a plain image (no size pipeline). */}
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img
            src={story.cover_url}
            alt=""
            loading="lazy"
            className="size-full object-cover transition-transform duration-300 group-hover:scale-[1.03]"
          />
          {rank ? <RankBadge rank={rank} className="absolute top-2 left-2" /> : null}
        </div>
      ) : null}

      <CardHeader className="gap-2">
        {categories.length > 0 || story.is_ai_generated || (rank && !story.cover_url) ? (
          <div className="flex flex-wrap items-center gap-1">
            {rank && !story.cover_url ? <RankBadge rank={rank} /> : null}
            {story.is_ai_generated ? <AiBadge /> : null}
            {categories.map((category) => (
              <Badge key={category.id} variant="outline" className="w-fit">
                <Link href={categoryPath(category.slug)}>{category.name}</Link>
              </Badge>
            ))}
          </div>
        ) : null}

        <CardTitle className="line-clamp-2 text-base leading-snug">
          <Link href={storyPath(story.id, story.title)} className="hover:text-primary">
            {story.title}
          </Link>
        </CardTitle>

        {story.description ? (
          <p className="line-clamp-2 text-sm leading-relaxed text-muted-foreground">
            {story.description}
          </p>
        ) : null}
      </CardHeader>

      <CardContent className="mt-auto flex flex-col gap-2.5">
        {visibleTags.length > 0 ? (
          <div className="flex flex-wrap gap-1">
            {visibleTags.map((tag) => (
              <Badge key={tag.id} variant="secondary" className="w-fit text-xs font-normal">
                <Link href={tagPath(tag.slug)}>{tag.name}</Link>
              </Badge>
            ))}
            {hiddenTags > 0 ? (
              <span className="self-center text-xs text-muted-foreground">
                +{formatNumber(hiddenTags)}
              </span>
            ) : null}
          </div>
        ) : null}

        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-border/70 pt-2.5 text-xs text-muted-foreground">
          <Stat
            icon={<EyeIcon aria-hidden="true" className="size-3.5" />}
            label={t("story.viewsLabel")}
            value={formatCompactNumber(story.view_count)}
            title={`${formatNumber(story.view_count)} ${t("story.viewsLabel").toLowerCase()}`}
          />
          <Stat
            icon={<HeartIcon aria-hidden="true" className="size-3.5" />}
            label={t("story.likesLabel")}
            value={formatCompactNumber(story.like_count)}
            title={`${formatNumber(story.like_count)} ${t("story.likesLabel").toLowerCase()}`}
          />
          <Stat
            icon={<ClockIcon aria-hidden="true" className="size-3.5" />}
            label={t("story.readingTimeLabel")}
            value={`${formatNumber(minutes)} ${t("story.minutes")}`}
          />
          <span className="ml-auto hidden sm:inline">{formatWordCount(story.word_count)}</span>
        </div>
      </CardContent>
    </Card>
  );
}

function Stat({
  icon,
  label,
  value,
  title,
}: {
  icon: ReactNode;
  label: string;
  value: string;
  title?: string;
}) {
  return (
    <span className="inline-flex items-center gap-1" title={title}>
      {icon}
      <span className="sr-only">{label}: </span>
      <span className="tabular-nums">{value}</span>
    </span>
  );
}

function RankBadge({ rank, className }: { rank: number; className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "grid size-6 place-items-center rounded-full bg-background/90 text-xs font-semibold text-primary ring-1 ring-primary/30 backdrop-blur",
        className,
      )}
    >
      {rank}
    </span>
  );
}
