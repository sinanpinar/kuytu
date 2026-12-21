import type { ReactNode } from "react";
import Link from "next/link";

import { StoryGrid } from "@/components/story/story-grid";
import type { StoryListItem } from "@/lib/api/catalog";
import { t } from "@/lib/i18n";

type Props = {
  title: string;
  subtitle: string;
  /** The "View all" destination: the catalogue, usually pre-sorted (`/stories?sort=most_read`). */
  href: string;
  stories: StoryListItem[];
  /** Accessible name of the list; defaults to the title. */
  label?: string;
  /** Rank badges 1–3 on the first cards — for the readership rails. */
  ranked?: boolean;
  infeed?: { after: number; node: ReactNode };
};

/**
 * One home shelf: a heading, a one-line reason for the order and the cards.
 *
 * A rail with nothing in it renders nothing — an empty shelf with a "View all" link is a dead end.
 */
export function StoryRail({ title, subtitle, href, stories, label, ranked, infeed }: Props) {
  if (stories.length === 0) return null;

  return (
    <section className="flex flex-col gap-(--density-gap)">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h2 className="font-heading text-xl font-medium tracking-tight">{title}</h2>
          <p className="text-sm text-muted-foreground">{subtitle}</p>
        </div>
        <Link href={href} className="text-sm text-primary underline underline-offset-4">
          {t("home.viewAll")}
        </Link>
      </div>
      <StoryGrid stories={stories} label={label ?? title} ranked={ranked} infeed={infeed} />
    </section>
  );
}
