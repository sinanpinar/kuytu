import type { Metadata } from "next";

import { ProfileForm } from "@/components/account/profile-form";
import { DeleteAccountDialog } from "@/components/account/delete-account-dialog";
import { EmailChangeDialog } from "@/components/account/email-change-dialog";
import { ExportDataButton } from "@/components/account/export-data-button";
import { PasswordChangeDialog } from "@/components/account/password-change-dialog";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { getWallet } from "@/lib/api/money";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("account.settingsTitle"),
    t("account.settingsDescription"),
    "/account/settings",
  );
}

/**
 * Account settings owns every self-service control: the editable profile, the e-mail/password
 * dialogs, the data export and the danger zone. Sign-out lives on the overview page, so it is
 * not repeated here.
 */
export default async function AccountSettingsPage() {
  const user = await requireUser("/account/settings");
  const token = await readAccessToken();
  // The balance is needed here for one reason: the deletion dialog must state, in coins, what
  // stays behind (ADR-030).
  const wallet = token ? await getWallet(token, 0, 1) : null;

  return (
    <div className="flex flex-col gap-(--density-section)">
      <PageHeader
        title={t("account.settingsTitle")}
        description={t("account.settingsDescription")}
      />

      <SectionCard title={t("account.profileTitle")}>
        <ProfileForm displayName={user.display_name ?? null} biography={user.biography ?? null} />
      </SectionCard>

      <SectionCard title={t("account.securityTitle")}>
        <div className="flex flex-col gap-(--density-stack)">
          <p className="text-sm text-muted-foreground">{t("account.securityDescription")}</p>
          <div className="flex flex-wrap gap-2">
            <EmailChangeDialog />
            <PasswordChangeDialog />
          </div>
        </div>
      </SectionCard>

      <SectionCard title={t("account.exportTitle")}>
        <div className="flex flex-col gap-(--density-stack)">
          <p className="text-sm text-muted-foreground">{t("account.exportDescription")}</p>
          <div className="flex flex-wrap gap-2">
            <ExportDataButton />
          </div>
        </div>
      </SectionCard>

      <SectionCard title={t("account.dangerTitle")}>
        <div className="flex flex-col gap-(--density-stack)">
          <p className="text-sm text-muted-foreground">{t("account.dangerDescription")}</p>
          <p className="text-sm text-muted-foreground">{t("account.dangerBalanceNote")}</p>
          <div className="flex flex-wrap gap-2">
            <DeleteAccountDialog coinBalance={wallet?.balance ?? 0} />
          </div>
        </div>
      </SectionCard>
    </div>
  );
}
