import type { Metadata } from "next";

import { TaxonomyForm } from "@/components/admin/taxonomy-form";
import { TaxonomyTable } from "@/components/admin/taxonomy-table";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { getAdminCategories, getAdminTags } from "@/lib/api/admin";
import { readAccessToken } from "@/lib/auth/session";
import { t } from "@/lib/i18n";
import { noIndexMetadata } from "@/lib/seo";

type Props = { searchParams: Promise<{ sort?: string; order?: string }> };

export async function generateMetadata(): Promise<Metadata> {
  return noIndexMetadata(
    t("admin.taxonomyTitle"),
    t("admin.taxonomyDescription"),
    "/admin/taxonomy",
  );
}

/**
 * Category and tag management (ADR-037).
 *
 * The taxonomy was seeded by migration and only editable through SQL. The API existed (`PATCH`
 * `/categories/{id}`, `/tags/{id}`) with no screen, and the public lists hide inactive rows — so a
 * record switched off there could never be switched back on. This page lists everything, shows the
 * published-story count, and refuses a deactivation that would break a live category page.
 */
export default async function AdminTaxonomyPage({ searchParams }: Props) {
  const { sort, order } = await searchParams;
  const token = await readAccessToken();
  const [categories, tags] = token
    ? await Promise.all([
        getAdminCategories(token, { sort, order }),
        getAdminTags(token, { sort, order }),
      ])
    : [
        { rows: [], total: null },
        { rows: [], total: null },
      ];

  return (
    <div className="flex flex-col gap-(--density-section)">
      <PageHeader title={t("admin.taxonomyTitle")} description={t("admin.taxonomyDescription")} />

      <SectionCard title={t("admin.categoriesTitle")}>
        <div className="flex flex-col gap-(--density-stack)">
          {categories.total !== null ? (
            <p className="text-xs text-muted-foreground">
              {t("admin.usersCount").replace("{count}", String(categories.total))}
            </p>
          ) : null}
          <TaxonomyTable kind="category" rows={categories.rows} />
          <div className="border-t border-border pt-(--density-gap)">
            <TaxonomyForm kind="category" />
          </div>
        </div>
      </SectionCard>

      <SectionCard title={t("admin.tagsTitle")}>
        <div className="flex flex-col gap-(--density-stack)">
          {tags.total !== null ? (
            <p className="text-xs text-muted-foreground">
              {t("admin.usersCount").replace("{count}", String(tags.total))}
            </p>
          ) : null}
          <TaxonomyTable kind="tag" rows={tags.rows} />
          <div className="border-t border-border pt-(--density-gap)">
            <TaxonomyForm kind="tag" />
          </div>
        </div>
      </SectionCard>
    </div>
  );
}
