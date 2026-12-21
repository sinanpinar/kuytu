import type { Metadata } from "next";

import { SettingsForm } from "@/components/admin/settings-form";
import { getAdminAppSettings } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("admin.settingsTitle"),
    t("admin.settingsDescription"),
    "/admin/settings",
  );
}

export default async function AdminSettingsPage() {
  const token = await readAccessToken();
  const settings = token ? await getAdminAppSettings(token) : { settings: [] };

  return (
    <section className="flex flex-col gap-(--density-gap)">
      <SettingsForm initial={settings} />
    </section>
  );
}
