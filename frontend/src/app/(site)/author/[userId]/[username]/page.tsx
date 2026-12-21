import type { Metadata } from "next";
import Link from "next/link";
import { notFound, permanentRedirect } from "next/navigation";

import { AdSlot } from "@/components/ads/ad-slot";
import { AuthorAvatar } from "@/components/author/author-avatar";
import { AuthorHero } from "@/components/author/author-hero";
import { Pager } from "@/components/pagination/pager";
import { JsonLd } from "@/components/seo/json-ld";
import { SocialActions } from "@/components/social/social-actions";
import { TipForm, TipSignInPrompt } from "@/components/social/tip-form";
import { SortChips } from "@/components/stories/sort-chips";
import { StoryGrid } from "@/components/story/story-grid";
import { buttonVariants } from "@/components/ui/button";
import { SectionCard } from "@/components/ui/section-card";
import { getAuthor, getAuthorStoriesPage } from "@/lib/api/catalog";
import { getWallet } from "@/lib/api/money";
import {
  fetchFollowers,
  fetchFollowing,
  fetchTipConfig,
  fetchUserSocialState,
} from "@/lib/api/social";
import { getPlacement } from "@/lib/ads/placements";
import { readAccessToken } from "@/lib/auth/session";
import { formatDate, formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import {
  firstValue,
  parseSkip,
  parseSort,
  type RawSearchParams,
  type SortOrder,
} from "@/lib/search-params";
import { authorPath, pageMetadata, slugify } from "@/lib/seo";
import { authorStructuredData } from "@/lib/structured-data";
import { cn } from "@/lib/utils";

type Params = { userId: string; username: string };
type Props = {
  params: Promise<Params>;
  searchParams: Promise<RawSearchParams>;
};

const AUTHOR_PAGE_SIZE = 12;
const PEOPLE_PAGE_SIZE = 24;
type PeopleSide = "followers" | "following";

function parseUserId(raw: string): number | null {
  const id = Number.parseInt(raw, 10);
  return Number.isFinite(id) && id > 0 ? id : null;
}

/** The author page's own query string: shelf order, people tab and one offset per list (ADR-137). */
function authorHref(
  base: string,
  state: { people?: PeopleSide; sort?: SortOrder; skip?: number; peopleSkip?: number },
): string {
  const params = new URLSearchParams();
  if (state.sort && state.sort !== "newest") params.set("sort", state.sort);
  if (state.people === "following") params.set("people", "following");
  if (state.skip) params.set("skip", String(state.skip));
  if (state.peopleSkip) params.set("peopleSkip", String(state.peopleSkip));
  const search = params.toString();
  return search ? `${base}?${search}` : base;
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { userId } = await params;
  const id = parseUserId(userId);
  const author = id ? await getAuthor(id) : null;

  if (!author) {
    return pageMetadata({
      title: t("authorPage.notFoundTitle"),
      description: t("authorPage.notFoundDescription"),
      path: "/stories",
      index: false,
      follow: false,
    });
  }

  const name = author.display_name ?? author.username;
  return pageMetadata({
    title: `${name} (@${author.username})`,
    description: author.biography ?? t("authorPage.fallbackDescription", { name }),
    path: authorPath(author.id, author.username),
  });
}

/**
 * Public author profile: a hero (mark, name, biography, follow, facts), the published shelf with
 * the catalogue's own orders and a story count, the followers/following tabs with their totals,
 * and the tip card in a sidebar on wide screens.
 *
 * Only published stories are shown: `/users/{id}/stories` is public and never answers drafts
 * (BUG-010 keeps `role` unrendered). The shelf and the people list page independently — `skip`
 * owns the shelf, `peopleSkip` the people list (ADR-137).
 */
export default async function AuthorPage({ params, searchParams }: Props) {
  const { userId, username } = await params;
  const rawParams = await searchParams;
  const id = parseUserId(userId);
  if (!id) notFound();

  const skip = parseSkip(rawParams, AUTHOR_PAGE_SIZE);
  const sort = parseSort(rawParams);
  const people: PeopleSide = rawParams.people === "following" ? "following" : "followers";
  const peopleSkip = parseSkip({ skip: firstValue(rawParams.peopleSkip) }, PEOPLE_PAGE_SIZE);

  const [author, shelf] = await Promise.all([
    getAuthor(id),
    getAuthorStoriesPage(id, { skip, limit: AUTHOR_PAGE_SIZE, sort }),
  ]);
  if (!author) notFound();

  // Same URL policy as stories (ADR-05): the id is the key, the username is the readable half.
  if (username !== slugify(author.username)) {
    permanentRedirect(authorPath(author.id, author.username));
  }

  const token = await readAccessToken();
  const [social, peoplePage, tipConfig, wallet] = await Promise.all([
    fetchUserSocialState(author.id, token),
    people === "followers"
      ? fetchFollowers(author.id, peopleSkip, PEOPLE_PAGE_SIZE)
      : fetchFollowing(author.id, peopleSkip, PEOPLE_PAGE_SIZE),
    fetchTipConfig(),
    token ? getWallet(token, 0, 1) : Promise.resolve(null),
  ]);

  const displayName = author.display_name ?? author.username;
  const canonicalPath = authorPath(author.id, author.username);
  const loginHref = `/login?next=${encodeURIComponent(canonicalPath)}`;
  const stories = shelf.stories;
  const storyCount =
    shelf.total ?? (skip === 0 && stories.length < AUTHOR_PAGE_SIZE ? stories.length : null);
  const peopleTotal =
    peoplePage.total ??
    (peopleSkip === 0 && peoplePage.people.length < PEOPLE_PAGE_SIZE
      ? peoplePage.people.length
      : null);
  const storyCountLabel =
    storyCount === null
      ? null
      : t("authorPage.storiesCount", {
          count: formatNumber(storyCount),
          unit: storyCount === 1 ? t("seo.storyUnit") : t("seo.storiesUnit"),
        });

  const jsonLd = authorStructuredData({
    name: displayName,
    username: author.username,
    path: canonicalPath,
    biography: author.biography,
    joined: author.created_at,
  });

  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6 lg:px-8">
      <JsonLd data={jsonLd} />

      <AuthorHero
        displayName={displayName}
        username={author.username}
        biography={author.biography}
        storyCount={storyCount}
        followingCount={social.state.followingCount}
        joined={formatDate(author.created_at)}
        breadcrumb={[
          { label: t("nav.home"), href: "/" },
          { label: t("stories.title"), href: "/stories" },
          { label: displayName },
        ]}
        action={
          <SocialActions
            authorId={author.id}
            signedIn={social.signedIn}
            initial={social.state}
            loginHref={loginHref}
            signInHint={t("authorPage.followSignInHint")}
          />
        }
      />

      <div className="flex flex-col gap-(--density-section) lg:grid lg:grid-cols-[minmax(0,1fr)_320px] lg:items-start lg:gap-10">
        <div className="flex min-w-0 flex-col gap-(--density-section)">
          <section aria-labelledby="author-stories" className="flex flex-col gap-(--density-gap)">
            <div className="flex flex-wrap items-end justify-between gap-3">
              <div className="flex flex-col gap-0.5">
                <h2 id="author-stories" className="font-heading text-xl font-medium tracking-tight">
                  {t("authorPage.storiesTitle")}
                </h2>
                <p className="text-sm text-muted-foreground">
                  {t("authorPage.storiesSubtitle", { name: displayName })}
                  {storyCountLabel ? ` · ${storyCountLabel}` : ""}
                </p>
              </div>
              <Link href="/stories" className="text-sm text-primary underline underline-offset-4">
                {t("home.viewAll")}
              </Link>
            </div>

            {stories.length > 0 ? (
              <div className="flex flex-col gap-(--density-gap)">
                <SortChips basePath={canonicalPath} value={sort} />
                <StoryGrid
                  stories={stories}
                  label={`${displayName} — ${t("authorPage.storiesTitle")}`}
                  infeed={
                    getPlacement("list_infeed")?.enabled
                      ? { after: 6, node: <AdSlot placement="list_infeed" /> }
                      : undefined
                  }
                />
                {/* Above the pagination, never below it (ADR-133). */}
                <div className="flex justify-center">
                  <AdSlot placement="list_bottom" />
                </div>
                <Pager
                  basePath={canonicalPath}
                  query={{
                    sort: sort === "newest" ? undefined : sort,
                    people: people === "following" ? "following" : undefined,
                  }}
                  skip={skip}
                  limit={AUTHOR_PAGE_SIZE}
                  hasNext={stories.length === AUTHOR_PAGE_SIZE}
                  total={storyCount ?? undefined}
                />
              </div>
            ) : (
              <div className="flex flex-col gap-(--density-gap)">
                <p className="text-sm text-muted-foreground">
                  {skip > 0 ? t("pagination.pastLastPage") : t("authorPage.noStories")}
                </p>
                <div className="flex flex-wrap gap-2">
                  <Link
                    href={skip > 0 ? canonicalPath : "/stories"}
                    className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
                  >
                    {skip > 0 ? t("stories.firstPage") : t("authorPage.browseStories")}
                  </Link>
                </div>
              </div>
            )}
          </section>

          <section aria-labelledby="author-people" className="flex flex-col gap-(--density-gap)">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <h2 id="author-people" className="font-heading text-xl font-medium tracking-tight">
                {t("authorPage.peopleTitle")}
              </h2>
              <nav className="flex flex-wrap gap-1" aria-label={t("authorPage.peopleTitle")}>
                {(
                  [
                    ["followers", t("authorPage.followersTab"), social.state.followerCount],
                    ["following", t("authorPage.followingTab"), social.state.followingCount],
                  ] as const
                ).map(([key, label, count]) => (
                  <Link
                    key={key}
                    href={authorHref(canonicalPath, { people: key, sort })}
                    aria-current={people === key ? "page" : undefined}
                    className={cn(
                      "inline-flex h-8 items-center gap-1.5 rounded-full border px-3 text-xs font-medium transition-colors",
                      people === key
                        ? "border-primary bg-primary text-primary-foreground"
                        : "border-border text-muted-foreground hover:bg-muted hover:text-foreground",
                    )}
                  >
                    {label}
                    <span className="font-mono tabular-nums opacity-80">{formatNumber(count)}</span>
                  </Link>
                ))}
              </nav>
            </div>

            {peoplePage.people.length > 0 ? (
              <>
                <ul className="grid gap-2 sm:grid-cols-2">
                  {peoplePage.people.map((person) => {
                    const personName = person.display_name ?? person.username;
                    return (
                      <li key={person.id}>
                        <Link
                          href={authorPath(person.id, person.username)}
                          prefetch={false}
                          className="flex h-full items-center gap-3 rounded-xl border border-border bg-card px-3 py-2.5 transition-colors hover:border-primary/40 hover:bg-muted/50"
                        >
                          <AuthorAvatar name={personName} />
                          <span className="flex min-w-0 flex-col">
                            <span className="truncate text-sm font-medium">{personName}</span>
                            <span className="truncate text-xs text-muted-foreground">
                              @{person.username}
                            </span>
                          </span>
                        </Link>
                      </li>
                    );
                  })}
                </ul>
                <Pager
                  basePath={canonicalPath}
                  query={{
                    people,
                    sort: sort === "newest" ? undefined : sort,
                  }}
                  skip={peopleSkip}
                  limit={PEOPLE_PAGE_SIZE}
                  hasNext={peoplePage.people.length === PEOPLE_PAGE_SIZE}
                  total={peopleTotal ?? undefined}
                  skipParam="peopleSkip"
                />
              </>
            ) : (
              <p className="text-sm text-muted-foreground">
                {people === "followers"
                  ? t("authorPage.followersEmpty")
                  : t("authorPage.followingEmpty")}
              </p>
            )}
          </section>
        </div>

        <aside className="flex flex-col gap-(--density-section) lg:sticky lg:top-24">
          <SectionCard title={t("authorPage.tipTitle")}>
            {social.signedIn && tipConfig ? (
              <TipForm
                authorId={author.id}
                balance={wallet?.balance ?? 0}
                minimum={tipConfig.minimum}
                maximum={tipConfig.maximum}
              />
            ) : (
              <TipSignInPrompt loginHref={loginHref} />
            )}
          </SectionCard>
        </aside>
      </div>
    </div>
  );
}
