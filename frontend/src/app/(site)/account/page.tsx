import { PenLineIcon, UserRoundIcon } from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";

import { AccountActions } from "@/components/account/account-actions";
import { AccountStats } from "@/components/account/account-stats";
import { AuthorAvatar } from "@/components/author/author-avatar";
import { Badge } from "@/components/ui/badge";
import { buttonVariants } from "@/components/ui/button";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { getMySubscription, getWallet } from "@/lib/api/money";
import { getFavoriteStoryIds, getUnreadNotificationCount } from "@/lib/api/reader";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { formatCoins, formatDate, formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { authorPath } from "@/lib/paths";
import { noIndexMetadata } from "@/lib/seo";
import { SUBSCRIPTION_STATUS } from "@/lib/status";
import { cn } from "@/lib/utils";

/** The API caps one page at 100 rows; the overview reads that much to count saved stories. */
const SAVED_COUNT_LIMIT = 100;

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("account.title"), t("account.description"), "/account");
}

/**
 * Guarded account overview: who the reader is, the four numbers a reader checks first (wallet,
 * saved stories, unread notifications, subscription) and the sign-out controls.
 *
 * Every editable control (profile, e-mail, password, data export, account closure) lives in
 * Account settings; this page only reads. There is no "verified / not verified" badge any more —
 * an account only exists once its address confirmed itself during sign-up (ADR-020), so the state
 * would always read the same.
 *
 * Every read here is personal and therefore uncached; each helper answers `null`/`0`/`[]` when
 * the API is briefly unavailable, so one failing stat never takes the page down (ADR-139).
 */
export default async function AccountPage() {
  const user = await requireUser("/account");
  const token = await readAccessToken();

  const data = token
    ? await Promise.all([
        getWallet(token, 0, 1),
        getUnreadNotificationCount(token),
        getFavoriteStoryIds(token, user.id, { skip: 0, limit: SAVED_COUNT_LIMIT }),
        getMySubscription(token),
      ])
    : null;

  const wallet = data?.[0] ?? null;
  const unread = data?.[1] ?? 0;
  const favorites = data?.[2] ?? [];
  const subscription = data?.[3] ?? null;

  const subscriptionEntry = subscription ? SUBSCRIPTION_STATUS[subscription.status] : undefined;
  const subscriptionLabel = subscription
    ? subscriptionEntry
      ? t(subscriptionEntry.label)
      : subscription.status
    : t("account.overview.subscriptionNone");

  const displayName = user.display_name ?? user.username;

  return (
    <div className="flex flex-col gap-(--density-section)">
      <PageHeader title={t("account.title")} description={t("account.description")} />

      <SectionCard>
        <div className="flex flex-col gap-(--density-stack) sm:flex-row sm:items-start sm:gap-5">
          <AuthorAvatar name={displayName} size="lg" />
          <div className="flex min-w-0 flex-1 flex-col gap-1.5">
            <div className="flex flex-wrap items-center gap-2">
              <p className="font-heading text-xl font-semibold tracking-tight break-words">
                {displayName}
              </p>
              {/* Role is display-only; every action is re-checked by the backend. */}
              <Badge variant="outline" className="capitalize">
                {user.role}
              </Badge>
            </div>
            <p className="text-sm text-muted-foreground">@{user.username}</p>
            <p className="text-sm leading-relaxed whitespace-pre-line text-muted-foreground">
              {user.biography ?? t("account.noBiography")}
            </p>
            <div className="mt-2 flex flex-wrap gap-2">
              <Link href="/account/settings" className={cn(buttonVariants({ size: "sm" }))}>
                <PenLineIcon aria-hidden="true" />
                {t("account.editProfile")}
              </Link>
              <Link
                href={authorPath(user.id, user.username)}
                className={cn(buttonVariants({ variant: "outline", size: "sm" }))}
              >
                <UserRoundIcon aria-hidden="true" />
                {t("account.viewPublicProfile")}
              </Link>
            </div>
          </div>
        </div>
      </SectionCard>

      {data ? (
        <section className="flex flex-col gap-(--density-gap)">
          <h2 className="font-heading text-sm font-medium">{t("account.overview.statsTitle")}</h2>
          <AccountStats
            label={t("account.overview.statsTitle")}
            items={[
              {
                href: "/wallet",
                label: t("account.overview.walletLabel"),
                value: formatCoins(wallet?.balance ?? 0),
              },
              {
                href: "/account/library",
                label: t("account.overview.savedLabel"),
                value:
                  favorites.length >= SAVED_COUNT_LIMIT
                    ? t("account.overview.savedCapped", {
                        count: formatNumber(favorites.length),
                      })
                    : formatNumber(favorites.length),
              },
              {
                href: "/account/notifications?filter=unread",
                label: t("account.overview.unreadLabel"),
                value: formatNumber(unread),
              },
              {
                href: "/subscription",
                label: t("account.overview.subscriptionLabel"),
                value: subscriptionLabel,
                hint: subscription?.plan?.name ?? undefined,
              },
            ]}
          />
        </section>
      ) : null}

      <SectionCard title={t("account.overview.detailsTitle")}>
        <div className="flex flex-col gap-(--density-stack)">
          <dl className="grid gap-(--density-gap) sm:grid-cols-3">
            <div>
              <dt className="text-xs text-muted-foreground">{t("account.email")}</dt>
              <dd className="text-sm break-all">{user.email}</dd>
            </div>
            <div>
              <dt className="text-xs text-muted-foreground">{t("account.role")}</dt>
              <dd className="text-sm capitalize">{user.role}</dd>
            </div>
            <div>
              <dt className="text-xs text-muted-foreground">{t("account.joined")}</dt>
              <dd className="text-sm">{formatDate(user.created_at)}</dd>
            </div>
          </dl>
          <p className="text-xs text-muted-foreground">{t("account.selfServiceNote")}</p>
        </div>
      </SectionCard>

      <SectionCard title={t("account.logout")}>
        <AccountActions />
      </SectionCard>
    </div>
  );
}
