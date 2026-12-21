import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { AuthorAvatar } from "@/components/author/author-avatar";
import { SanctionForm } from "@/components/moderation/sanction-form";
import { Breadcrumbs } from "@/components/ui/breadcrumbs";
import { StatusBadge } from "@/components/ui/status-badge";
import { getAuthor } from "@/lib/api/catalog";
import { getUserProposals } from "@/lib/api/moderation";
import { readAccessToken } from "@/lib/auth/session";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { authorPath } from "@/lib/paths";
import { noIndexMetadata } from "@/lib/seo";
import { NOTE_KIND } from "@/lib/status";

type Props = { params: Promise<{ userId: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("moderation.userTitle"), t("moderation.userDescription"), "/moderation");
}

/**
 * One account's sanction page: who the account is, the sanction proposals automation left for
 * a human and the sanction form.
 *
 * The proposals used to print the raw note kind and an id that fell back to the word
 * "automation"; the kind now goes through its map and the proposer is named for what it is
 * (ADR-141).
 */
export default async function ModerationUserPage({ params }: Props) {
  const { userId } = await params;
  const id = Number.parseInt(userId, 10);
  if (!Number.isFinite(id) || id <= 0) notFound();

  const author = await getAuthor(id);
  if (!author) notFound();

  const token = await readAccessToken();
  const proposals = token ? await getUserProposals(token, id) : [];
  const displayName = author.display_name ?? author.username;

  return (
    <section className="flex flex-col gap-(--density-section)">
      <header className="flex flex-col gap-(--density-gap)">
        <Breadcrumbs
          items={[
            { label: t("moderation.title"), href: "/moderation" },
            { label: t("moderation.userTitle") },
          ]}
        />
        <div className="flex flex-wrap items-start gap-4">
          <AuthorAvatar name={displayName} size="lg" />
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            <h2 className="font-heading text-xl font-semibold tracking-tight break-words">
              {t("moderation.userTitle")}
            </h2>
            <p className="text-sm text-muted-foreground">{t("moderation.userDescription")}</p>
            <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
              <Link
                href={authorPath(author.id, author.username)}
                className="text-primary hover:underline"
              >
                {displayName} (@{author.username})
              </Link>
              <span aria-hidden="true">·</span>
              <span className="font-mono">#{author.id}</span>
              <span aria-hidden="true">·</span>
              <span>
                {t("account.joined")} {formatDate(author.created_at)}
              </span>
            </div>
          </div>
        </div>
      </header>

      {proposals.length > 0 ? (
        <section
          aria-labelledby="moderation-proposals-title"
          className="flex flex-col gap-2 rounded-xl border border-destructive/50 bg-destructive/5 p-(--density-inset)"
        >
          <h3
            id="moderation-proposals-title"
            className="font-heading text-sm font-medium text-destructive"
          >
            {t("moderation.sanctionProposals")}
          </h3>
          <ul className="flex flex-col gap-2">
            {proposals.map((proposal) => (
              <li key={proposal.id} className="rounded-lg border border-destructive/30 p-2">
                <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                  <StatusBadge value={proposal.kind} map={NOTE_KIND} />
                  <span className="inline-flex items-center gap-1">
                    {t("moderation.proposalFrom")}:
                    {proposal.author_user_id
                      ? `#${proposal.author_user_id}`
                      : proposal.service_account_id
                        ? `${t("moderation.serviceAccount")} #${proposal.service_account_id}`
                        : t("moderation.automation")}
                  </span>
                  <span>{formatDate(proposal.created_at)}</span>
                </div>
                <p className="mt-1 text-sm whitespace-pre-line">{proposal.body}</p>
              </li>
            ))}
          </ul>
          <p className="text-xs text-muted-foreground">{t("moderation.proposalHint")}</p>
        </section>
      ) : null}

      <section
        aria-labelledby="moderation-sanction-title"
        className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)"
      >
        <h3 id="moderation-sanction-title" className="font-heading text-sm font-medium">
          {t("moderation.userTitle")}
        </h3>
        <SanctionForm userId={author.id} />
      </section>
    </section>
  );
}
