import type { Metadata } from "next";

import { EmptyState } from "@/components/feedback/empty-state";
import { Pager } from "@/components/pagination/pager";
import { StoryGrid } from "@/components/story/story-grid";
import { PageHeader } from "@/components/ui/page-header";
import { getStory, type StoryDetail } from "@/lib/api/catalog";
import { getFavoriteStoryIds } from "@/lib/api/reader";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";
import { parseSkip } from "@/lib/search-params";

const PAGE_SIZE = 20;

type Props = { searchParams: Promise<{ skip?: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("library.title"), t("library.description"), "/account/library");
}

/**
 * Saved stories, newest favourite first.
 *
 * Favourites are stored as ids and the endpoint reports no total (gap G-05), so this page reads
 * one id more than it shows: a page that came back full proves a next page exists, and the pager
 * stays honest without inventing a count (ADR-139). A favourite that is no longer published drops
 * out of the grid and is called out in one quiet line.
 */
export default async function LibraryPage({ searchParams }: Props) {
  const user = await requireUser("/account/library");
  const params = await searchParams;
  const skip = parseSkip(params, PAGE_SIZE);

  const token = await readAccessToken();
  const ids = token
    ? await getFavoriteStoryIds(token, user.id, { skip, limit: PAGE_SIZE + 1 })
    : [];
  const hasNext = ids.length > PAGE_SIZE;
  const pageIds = ids.slice(0, PAGE_SIZE);

  const resolved = await Promise.all(pageIds.map((id) => getStory(id)));
  const stories = resolved.filter((story): story is StoryDetail => Boolean(story));
  const unavailable = resolved.length - stories.length;

  const countLabel =
    stories.length > 0
      ? t("library.countLabel", {
          count: formatNumber(stories.length),
          unit: stories.length === 1 ? t("seo.storyUnit") : t("seo.storiesUnit"),
        })
      : null;

  return (
    <div className="flex flex-col gap-(--density-section)">
      <PageHeader
        title={t("library.title")}
        description={t("library.description")}
        actions={
          countLabel ? <span className="text-sm text-muted-foreground">{countLabel}</span> : null
        }
      />

      {stories.length === 0 ? (
        <EmptyState
          title={t("library.emptyTitle")}
          description={t("library.emptyDescription")}
          action={{ label: t("library.browse"), href: "/stories" }}
        />
      ) : (
        <StoryGrid stories={stories} label={t("library.title")} />
      )}

      {unavailable > 0 && stories.length > 0 ? (
        <p className="text-xs text-muted-foreground">{t("library.unavailableNote")}</p>
      ) : null}

      {skip > 0 || hasNext ? (
        <Pager
          basePath="/account/library"
          query={{}}
          skip={skip}
          limit={PAGE_SIZE}
          hasNext={hasNext}
        />
      ) : null}
    </div>
  );
}
