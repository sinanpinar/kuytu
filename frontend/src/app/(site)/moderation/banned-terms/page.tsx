import type { Metadata } from "next";

import { EmptyState } from "@/components/feedback/empty-state";
import { BannedTermForm, DeleteTermButton } from "@/components/moderation/banned-term-form";
import { Pager } from "@/components/pagination/pager";
import { Badge } from "@/components/ui/badge";
import { getBannedTerms } from "@/lib/api/moderation";
import { readAccessToken } from "@/lib/auth/session";
import { formatDate, formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { parseSkip } from "@/lib/search-params";
import { noIndexMetadata } from "@/lib/seo";

/** The page size this list asks for; the pager and `parseSkip` must agree on it (ADR-116). */
const PAGE_SIZE = 100;

type Props = { searchParams: Promise<{ skip?: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("moderation.bannedTermsTitle"),
    t("moderation.bannedTermsDescription"),
    "/moderation/banned-terms",
  );
}

export default async function BannedTermsPage({ searchParams }: Props) {
  const raw = await searchParams;
  const skip = parseSkip(raw, PAGE_SIZE);
  const token = await readAccessToken();
  const page = token
    ? await getBannedTerms(token, { skip, limit: PAGE_SIZE })
    : { terms: [], total: null };
  const terms = page.terms;

  const pastLastPage = terms.length === 0 && skip > 0;
  const range =
    page.total === null || terms.length === 0
      ? null
      : t("admin.rangeLabel")
          .replace("{from}", formatNumber(skip + 1))
          .replace("{to}", formatNumber(skip + terms.length))
          .replace("{total}", formatNumber(page.total));

  return (
    <section className="flex flex-col gap-(--density-gap)">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h2 className="font-heading text-lg font-medium tracking-tight">
            {t("moderation.bannedTermsTitle")}
          </h2>
          <p className="text-sm text-muted-foreground">{t("moderation.bannedTermsDescription")}</p>
        </div>
        {page.total !== null ? (
          <Badge variant="secondary">
            {t("moderation.termsCount", { count: formatNumber(page.total) })}
          </Badge>
        ) : null}
      </div>

      <BannedTermForm />

      {range ? <p className="text-xs text-muted-foreground tabular-nums">{range}</p> : null}

      {terms.length === 0 ? (
        pastLastPage ? (
          <EmptyState
            title={t("pagination.pastLastPage")}
            description={t("moderation.termsEmptyDescription")}
            action={{ label: t("moderation.bannedTermsTitle"), href: "/moderation/banned-terms" }}
          />
        ) : (
          <EmptyState
            title={t("moderation.termsEmpty")}
            description={t("moderation.termsEmptyDescription")}
          />
        )
      ) : (
        <ul className="divide-y divide-border rounded-xl border border-border">
          {terms.map((term) => (
            <li
              key={term.id}
              className="flex flex-wrap items-center justify-between gap-3 px-(--density-inset) py-(--density-gap)"
            >
              <span className="flex min-w-0 items-center gap-2">
                <span className="truncate font-mono text-sm">{term.term}</span>
                {term.is_regex ? <Badge variant="outline">{t("moderation.isRegex")}</Badge> : null}
              </span>
              <span className="flex items-center gap-3">
                <span className="text-xs text-muted-foreground">{formatDate(term.created_at)}</span>
                <DeleteTermButton termId={term.id} term={term.term} />
              </span>
            </li>
          ))}
        </ul>
      )}

      {page.total !== null && page.total > 0 ? (
        <Pager
          basePath="/moderation/banned-terms"
          query={{}}
          skip={skip}
          limit={PAGE_SIZE}
          hasNext={skip + terms.length < page.total}
          total={page.total}
        />
      ) : null}
    </section>
  );
}
