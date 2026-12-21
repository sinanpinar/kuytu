import Link from "next/link";

import { Badge } from "@/components/ui/badge";
import { buttonVariants } from "@/components/ui/button";
import { StatGrid } from "@/components/ui/stat";
import type { AuthorDeclaration, AuthorHistory, BannedTermHit } from "@/lib/api/moderation";
import { formatDate, formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Props = {
  /** `null` for an anonymous copyright notice: the counts are then empty and the link is absent. */
  authorId: number | null;
  history: AuthorHistory;
  declaration?: AuthorDeclaration | null;
  hits?: BannedTermHit[];
  /** Show the declaration block (story cases carry it; chapter cases do not). */
  showDeclaration?: boolean;
};

/**
 * What a moderator needs to know about the author before deciding: the counts, the sanction state,
 * the declaration and the banned-term hits — and a link to the user's sanction page.
 *
 * The three case pages printed this as three different blocks of raw keys and bare numbers
 * (ADR-141). The sanctions are stated in words (`Ban active` / `Shadow banned` / no sanction)
 * rather than as `1 ban · 0 suspend`.
 */
export function AuthorHistoryCard({
  authorId,
  history,
  declaration,
  hits = [],
  showDeclaration = false,
}: Props) {
  const sanctions = history.sanctions ?? { bans: 0, suspensions: 0, shadow_banned: false };
  const sanctioned = sanctions.bans > 0 || sanctions.suspensions > 0 || sanctions.shadow_banned;
  const labels = {
    stories: t("moderation.authorHistoryFields.stories"),
    published: t("moderation.authorHistoryFields.published"),
    rejected: t("moderation.authorHistoryFields.rejected"),
    reports: t("moderation.authorHistoryFields.reports"),
    bans: t("moderation.authorHistoryFields.bans"),
    suspensions: t("moderation.authorHistoryFields.suspensions"),
    shadowBan: t("moderation.authorHistoryFields.shadowBan"),
    accountAge: t("moderation.authorHistoryFields.accountAge"),
    days: (days: number) => t("moderation.authorHistoryFields.days", { days }),
    yes: t("moderation.authorHistoryFields.yes"),
    no: t("moderation.authorHistoryFields.no"),
  };

  return (
    <section
      aria-labelledby="moderation-author-history-title"
      className="flex flex-col gap-(--density-stack) rounded-xl border border-border p-(--density-inset)"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 id="moderation-author-history-title" className="font-heading text-sm font-medium">
          {t("moderation.authorHistory")}
        </h3>
        {authorId !== null ? (
          <Link
            href={`/moderation/users/${authorId}`}
            className={cn(buttonVariants({ variant: "outline", size: "xs" }))}
          >
            {t("moderation.viewAuthor")}
          </Link>
        ) : null}
      </div>

      {authorId === null ? (
        <p className="text-sm text-muted-foreground">{t("moderation.anonymousReporter")}</p>
      ) : (
        <>
          <StatGrid
            columns={4}
            items={[
              { label: labels.stories, value: formatNumber(history.stories_total) },
              { label: labels.published, value: formatNumber(history.stories_published) },
              { label: labels.rejected, value: formatNumber(history.stories_rejected) },
              { label: labels.reports, value: formatNumber(history.content_reports) },
              { label: labels.bans, value: formatNumber(sanctions.bans) },
              { label: labels.suspensions, value: formatNumber(sanctions.suspensions) },
              {
                label: labels.shadowBan,
                value: sanctions.shadow_banned ? labels.yes : labels.no,
              },
              { label: labels.accountAge, value: labels.days(history.account_age_days) },
            ]}
          />

          <div className="flex flex-wrap items-center gap-2">
            {sanctions.bans > 0 ? (
              <Badge variant="destructive">{t("moderation.activeBan")}</Badge>
            ) : null}
            {sanctions.suspensions > 0 ? (
              <Badge variant="destructive">{t("moderation.activeSuspension")}</Badge>
            ) : null}
            {sanctions.shadow_banned ? (
              <Badge variant="outline">{t("moderation.activeShadowBan")}</Badge>
            ) : null}
            {!sanctioned ? (
              <span className="text-xs text-muted-foreground">{t("moderation.noSanction")}</span>
            ) : null}
          </div>
        </>
      )}

      {showDeclaration ? (
        <div className="flex flex-col gap-1 border-t border-border pt-(--density-gap)">
          <h4 className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
            {t("moderation.declaration")}
          </h4>
          <p className="text-xs text-muted-foreground">
            {declaration?.declared_at
              ? `${t("moderation.submitted")}: ${formatDate(declaration.declared_at)}`
              : t("moderation.notSet")}
          </p>
        </div>
      ) : null}

      <div className="flex flex-col gap-1.5 border-t border-border pt-(--density-gap)">
        <h4 className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
          {t("moderation.bannedTermHits")}
        </h4>
        {hits.length === 0 ? (
          <p className="text-xs text-muted-foreground">{t("moderation.noBannedTerms")}</p>
        ) : (
          <ul className="flex flex-col gap-1.5 text-xs">
            {hits.map((hit, index) => (
              <li
                key={`${hit.term}-${hit.field}-${index}`}
                className="flex flex-col gap-1 rounded-lg border border-destructive/30 bg-destructive/5 p-2"
              >
                <span className="flex flex-wrap items-center gap-2">
                  <span className="font-mono">{hit.term}</span>
                  <Badge variant="outline">{hit.field}</Badge>
                  {hit.forced_human ? (
                    <Badge variant="destructive">{t("moderation.forced")}</Badge>
                  ) : null}
                </span>
                <p className="text-muted-foreground">{hit.excerpt}</p>
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}
