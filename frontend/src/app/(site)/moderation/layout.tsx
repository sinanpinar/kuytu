import type { ReactNode } from "react";

import { SectionNav, moderationNav } from "@/components/admin/section-nav";
import { PageHeader } from "@/components/ui/page-header";
import { requireRole } from "@/lib/auth/require-role";
import { t } from "@/lib/i18n";

/** Every moderation page is guarded here; the backend re-checks each action. */
export default async function ModerationLayout({ children }: { children: ReactNode }) {
  await requireRole("moderator", "/moderation");

  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6">
      <div className="flex flex-col gap-(--density-gap)">
        <PageHeader title={t("moderation.title")} description={t("moderation.description")} />
        <SectionNav items={moderationNav} label={t("moderation.title")} />
      </div>
      {children}
    </div>
  );
}
