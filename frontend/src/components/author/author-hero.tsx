import type { ReactNode } from "react";

import { AuthorAvatar } from "@/components/author/author-avatar";
import { Breadcrumbs, type Crumb } from "@/components/ui/breadcrumbs";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";

type Props = {
  displayName: string;
  username: string;
  biography?: string | null;
  /** Total published stories (`null` when the API did not answer a count). */
  storyCount: number | null;
  followingCount: number;
  /** Already-formatted join date. */
  joined: string;
  breadcrumb: Crumb[];
  /** The follow island (a client component rendered by the page). */
  action: ReactNode;
};

/**
 * The author profile's header: mark, name, handle, biography, the follow action and the fact
 * strip (stories · following · joined).
 *
 * The follower count lives on the Follow button (the island keeps it live after a click); the
 * strip carries the two numbers that do not change with the viewer, so no counter is printed
 * twice on one screen. The `<h1>` is the display name — the same heading the page always had.
 */
export function AuthorHero({
  displayName,
  username,
  biography,
  storyCount,
  followingCount,
  joined,
  breadcrumb,
  action,
}: Props) {
  return (
    <section className="relative overflow-hidden rounded-2xl border border-border bg-card">
      <div
        aria-hidden="true"
        className="pointer-events-none absolute -top-24 -right-16 size-72 rounded-full bg-primary/10 blur-3xl"
      />
      <div className="relative flex flex-col gap-5 px-6 py-6 sm:px-8 sm:py-8">
        <Breadcrumbs items={breadcrumb} />

        <div className="flex flex-col gap-4 sm:flex-row sm:items-start sm:gap-6">
          <AuthorAvatar name={displayName} size="lg" />
          <div className="flex min-w-0 flex-1 flex-col gap-1.5">
            <h1 className="font-heading text-2xl font-semibold tracking-tight text-balance break-words sm:text-3xl">
              {displayName}
            </h1>
            <p className="text-sm text-muted-foreground">@{username}</p>
            {biography ? (
              <p className="mt-1 max-w-2xl text-sm leading-relaxed text-muted-foreground">
                {biography}
              </p>
            ) : null}
            <div className="mt-2">{action}</div>
          </div>
        </div>

        <dl className="grid grid-cols-3 gap-(--density-gap) text-sm">
          <div className="flex flex-col gap-0.5 rounded-lg border border-border/70 bg-background/60 px-3 py-2">
            <dt className="text-xs text-muted-foreground">{t("authorPage.stats.stories")}</dt>
            <dd className="font-medium tabular-nums">
              {storyCount === null ? "—" : formatNumber(storyCount)}
            </dd>
          </div>
          <div className="flex flex-col gap-0.5 rounded-lg border border-border/70 bg-background/60 px-3 py-2">
            <dt className="text-xs text-muted-foreground">{t("authorPage.stats.following")}</dt>
            <dd className="font-medium tabular-nums">{formatNumber(followingCount)}</dd>
          </div>
          <div className="flex flex-col gap-0.5 rounded-lg border border-border/70 bg-background/60 px-3 py-2">
            <dt className="text-xs text-muted-foreground">{t("authorPage.stats.joined")}</dt>
            <dd className="font-medium">{joined}</dd>
          </div>
        </dl>
      </div>
    </section>
  );
}
