import type { Metadata } from "next";

import { IntegrationsForm } from "@/components/admin/integrations-form";
import { getAdminIntegrations } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("admin.integrationsTitle"),
    t("admin.integrationsDescription"),
    "/admin/integrations",
  );
}

export default async function AdminIntegrationsPage() {
  const token = await readAccessToken();
  const integrations = token ? await getAdminIntegrations(token) : [];

  return (
    <section className="flex flex-col gap-(--density-gap)">
      <div className="flex flex-col gap-1">
        <h2 className="font-heading text-lg font-medium tracking-tight">
          {t("admin.integrationsTitle")}
        </h2>
        <p className="text-sm text-muted-foreground">{t("admin.integrationsDescription")}</p>
      </div>
      <IntegrationsForm integrations={integrations} />
    </section>
  );
}
