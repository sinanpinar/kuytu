import type { ReactNode } from "react";

import { SectionNav, adminNav } from "@/components/admin/section-nav";
import { PageHeader } from "@/components/ui/page-header";
import { requireRole } from "@/lib/auth/require-role";
import { t } from "@/lib/i18n";

/** Admin area guard. A moderator who opens these routes gets a 404, not a forbidden page. */
export default async function AdminLayout({ children }: { children: ReactNode }) {
  await requireRole("admin", "/admin");

  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6">
      <div className="flex flex-col gap-(--density-gap)">
        <PageHeader title={t("admin.title")} description={t("admin.description")} />
        <SectionNav items={adminNav} label={t("admin.title")} />
      </div>
      {children}
    </div>
  );
}
