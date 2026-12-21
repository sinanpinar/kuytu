import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { RoleForm } from "@/components/admin/role-form";
import { WalletAdjustForm } from "@/components/admin/wallet-adjust-form";
import { SanctionForm } from "@/components/moderation/sanction-form";
import { Badge } from "@/components/ui/badge";
import { getAdminUser } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

type Props = { params: Promise<{ userId: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("admin.walletTitle"), t("admin.walletDescription"), "/admin/users");
}

export default async function AdminUserPage({ params }: Props) {
  const { userId } = await params;
  const id = Number.parseInt(userId, 10);
  if (!Number.isFinite(id) || id <= 0) notFound();

  // The admin view, not the public profile: it also carries the address and the sanction state.
  const token = await readAccessToken();
  const user = token ? await getAdminUser(token, id) : null;
  if (!user) notFound();

  return (
    <section className="flex flex-col gap-(--density-section)">
      <div className="flex flex-col gap-1">
        <h2 className="font-heading text-lg font-medium tracking-tight">
          <Link href={`/author/${user.id}/${user.username}`} className="hover:text-primary">
            {user.display_name ?? user.username}
          </Link>{" "}
          <span className="font-mono text-sm text-muted-foreground">#{user.id}</span>
        </h2>
        <p className="text-sm text-muted-foreground">
          @{user.username} · {user.email} · {t("account.joined")} {formatDate(user.created_at)}
        </p>
        <div className="flex flex-wrap gap-1">
          <Badge variant="outline" className="capitalize">
            {user.role}
          </Badge>
          {user.banned_at ? (
            <Badge variant="destructive">{t("admin.userStatusBanned")}</Badge>
          ) : null}
          {user.suspended_until ? (
            <Badge variant="outline">
              {t("admin.userStatusSuspended")} · {formatDate(user.suspended_until)}
            </Badge>
          ) : null}
          {user.is_shadow_banned ? (
            <Badge variant="outline">{t("admin.userStatusShadowBanned")}</Badge>
          ) : null}
          {!user.is_active ? (
            <Badge variant="outline">{t("admin.userStatusInactive")}</Badge>
          ) : null}
        </div>
      </div>

      <div className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)">
        <h3 className="font-heading text-sm font-medium">{t("admin.walletTitle")}</h3>
        <p className="text-sm text-muted-foreground">{t("admin.walletDescription")}</p>
        <WalletAdjustForm userId={user.id} />
      </div>

      <div className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)">
        <h3 className="font-heading text-sm font-medium">{t("admin.roleLabel")}</h3>
        <p className="text-sm text-muted-foreground">{t("admin.roleDescription")}</p>
        <RoleForm userId={user.id} role={user.role} />
      </div>

      <div className="flex flex-col gap-2 rounded-xl border border-border p-(--density-inset)">
        <h3 className="font-heading text-sm font-medium">{t("moderation.userTitle")}</h3>
        <p className="text-sm text-muted-foreground">{t("moderation.userDescription")}</p>
        <SanctionForm userId={user.id} />
      </div>
    </section>
  );
}
