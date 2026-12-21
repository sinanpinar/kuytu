import type { Metadata } from "next";

import { BlocklistManager, type BlockedUser } from "@/components/account/blocklist-manager";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { getAuthor } from "@/lib/api/catalog";
import { getBlockedUserIds } from "@/lib/api/reader";
import { requireUser } from "@/lib/auth/require-user";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(t("blocked.title"), t("blocked.description"), "/account/blocked");
}

/**
 * Blocked accounts. The endpoint answers numeric ids only, so each id is resolved through the
 * public profile (`getAuthor`, cached) to show a name and a link instead of a raw number. A
 * profile that cannot be resolved (deleted or anonymised account) keeps its id and reads as a
 * deleted account; one failed lookup never hides the rest of the list (ADR-139).
 */
export default async function BlockedPage() {
  await requireUser("/account/blocked");
  const token = await readAccessToken();
  const ids = token ? await getBlockedUserIds(token) : [];

  const profiles = await Promise.allSettled(ids.map((id) => getAuthor(id)));
  const users: BlockedUser[] = ids.map((id, index) => {
    const result = profiles[index];
    const author = result?.status === "fulfilled" ? result.value : null;
    return {
      id,
      username: author?.username ?? null,
      displayName: author?.display_name ?? null,
    };
  });

  return (
    <div className="flex flex-col gap-(--density-section)">
      <PageHeader title={t("blocked.title")} description={t("blocked.description")} />
      <SectionCard>
        <BlocklistManager initial={users} />
      </SectionCard>
    </div>
  );
}
