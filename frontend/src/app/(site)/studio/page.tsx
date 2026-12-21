import { PenLineIcon } from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";

import { EmptyState } from "@/components/feedback/empty-state";
import { MyStories } from "@/components/studio/my-stories";
import { StudioHistory } from "@/components/studio/studio-history";
import {
  StoryFilterChips,
  parseStoryStatusFilter,
  type StoryStatusCounts,
} from "@/components/studio/story-filter-chips";
import { Badge } from "@/components/ui/badge";
import { buttonVariants } from "@/components/ui/button";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { StatGrid } from "@/components/ui/stat";
import { getMyStories } from "@/lib/api/studio";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";
import { firstValue } from "@/lib/search-params";
import { cn } from "@/lib/utils";

type Props = { searchParams: Promise<{ status?: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("studio.title"), t("studio.description"), "/studio");
}

/**
 * Studio landing page: the author's own stories (drafts included) plus the browser-local recent
 * list. The shelf carries at-a-glance counts, a `?status=` chip filter and per-story readership
 * numbers, so the page answers "what is live and who is reading it" without opening a story.
 */
export default async function StudioPage({ searchParams }: Props) {
  await requireUser("/studio");
  const params = await searchParams;
  const statusFilter = parseStoryStatusFilter(firstValue(params.status));

  const token = await readAccessToken();
  const stories = token ? await getMyStories(token) : [];

  const counts: StoryStatusCounts = {
    all: stories.length,
    draft: 0,
    pending_review: 0,
    published: 0,
    rejected: 0,
    unpublished: 0,
  };
  let totalReads = 0;
  for (const story of stories) {
    if (story.status in counts && story.status !== "all") {
      counts[story.status as keyof StoryStatusCounts] += 1;
    }
    totalReads += story.view_count;
  }

  const visible = statusFilter ? stories.filter((story) => story.status === statusFilter) : stories;

  return (
    <div className="flex w-full flex-col gap-(--density-section)">
      <PageHeader
        title={t("studio.title")}
        description={t("studio.description")}
        actions={
          <Link href="/studio/story/new" className={cn(buttonVariants())}>
            <PenLineIcon aria-hidden="true" />
            {t("studio.newStory")}
          </Link>
        }
      />

      {stories.length > 0 ? (
        <section className="flex flex-col gap-(--density-gap)">
          <h2 className="font-heading text-sm font-medium">{t("studio.overview.statsTitle")}</h2>
          <StatGrid
            items={[
              { label: t("studio.overview.storiesLabel"), value: formatNumber(stories.length) },
              { label: t("studio.overview.publishedLabel"), value: formatNumber(counts.published) },
              {
                label: t("studio.overview.inReviewLabel"),
                value: formatNumber(counts.pending_review),
              },
              { label: t("studio.overview.readsLabel"), value: formatNumber(totalReads) },
            ]}
          />
        </section>
      ) : null}

      <SectionCard
        title={t("studio.myStoriesTitle")}
        action={<Badge variant="secondary">{formatNumber(visible.length)}</Badge>}
      >
        <div className="flex flex-col gap-(--density-stack)">
          {stories.length > 0 ? <StoryFilterChips value={statusFilter} counts={counts} /> : null}
          {visible.length === 0 && statusFilter ? (
            <EmptyState
              title={t("studio.noStoriesInStatusTitle")}
              description={t("studio.noStoriesInStatusDescription")}
              action={{ label: t("studio.showAllStories"), href: "/studio" }}
            />
          ) : (
            <MyStories stories={visible} />
          )}
        </div>
      </SectionCard>

      <SectionCard title={t("studio.historyTitle")}>
        <StudioHistory />
      </SectionCard>
    </div>
  );
}
