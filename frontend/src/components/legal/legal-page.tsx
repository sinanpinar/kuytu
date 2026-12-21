import Link from "next/link";

import { LegalDocumentView } from "@/components/legal/legal-document";
import { LegalMeta } from "@/components/legal/legal-meta";
import { LegalRelated } from "@/components/legal/legal-related";
import { LegalToc } from "@/components/legal/legal-toc";
import { JsonLd } from "@/components/seo/json-ld";
import { PageHeader } from "@/components/ui/page-header";
import { SectionCard } from "@/components/ui/section-card";
import { t } from "@/lib/i18n";
import { LEGAL_CONTACTS, LEGAL_DOCUMENTS, availableContacts } from "@/lib/legal/config";
import { LEGAL_PAGES, legalDocument, relatedPages } from "@/lib/legal/pages";
import type { LegalPageId } from "@/lib/legal/types";
import { absoluteUrl } from "@/lib/seo";

/**
 * The shell every legal page shares.
 *
 * One composition instead of six copies: the heading pattern, the version line, the table of
 * contents, the width, the cross-links and the structured data are identical, so the six documents
 * cannot drift apart in layout or in metadata.
 */
export function LegalPage({ id }: { id: LegalPageId }) {
  const page = LEGAL_PAGES[id];
  const document = legalDocument(id);
  const related = relatedPages(id);
  const title = t(page.title);

  const structuredData = {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "WebPage",
        "@id": absoluteUrl(`${page.path}#webpage`),
        url: absoluteUrl(page.path),
        name: title,
        description: t(page.description),
        inLanguage: "en",
        datePublished: LEGAL_DOCUMENTS.effective,
        dateModified: LEGAL_DOCUMENTS.updated,
        isPartOf: {
          "@type": "WebSite",
          name: t("app.name"),
          url: absoluteUrl("/"),
        },
        ...(id === "contact" && availableContacts().length > 0
          ? {
              mainEntity: {
                "@type": "Organization",
                name: t("app.name"),
                contactPoint: availableContacts().map((key) => ({
                  "@type": "ContactPoint",
                  contactType: key,
                  email: LEGAL_CONTACTS[key].email,
                })),
              },
            }
          : {}),
      },
      {
        "@type": "BreadcrumbList",
        itemListElement: [
          {
            "@type": "ListItem",
            position: 1,
            name: t("nav.home"),
            item: absoluteUrl("/"),
          },
          {
            "@type": "ListItem",
            position: 2,
            name: title,
            item: absoluteUrl(page.path),
          },
        ],
      },
    ],
  };

  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6 lg:px-8">
      <JsonLd data={structuredData} />

      <div className="flex flex-col gap-(--density-gap)">
        <PageHeader
          eyebrow={t("legal.eyebrow")}
          title={title}
          description={t(page.description)}
          breadcrumb={[{ label: t("nav.home"), href: "/" }, { label: title }]}
        />
        <LegalMeta />
      </div>

      <div className="grid gap-(--density-section) lg:grid-cols-[minmax(0,1fr)_15rem] lg:items-start">
        <div className="min-w-0 max-w-3xl">
          <LegalDocumentView document={document} />
        </div>

        {/* On a phone the trail comes first — it is how a reader skips to the clause they want. */}
        <aside className="order-first flex flex-col gap-(--density-section) lg:order-none lg:sticky lg:top-20">
          <LegalToc document={document} />
          <LegalRelated pages={related} />
        </aside>
      </div>

      <SectionCard title={t("legal.questionsTitle")} description={t("legal.questionsBody")}>
        <Link
          href={LEGAL_PAGES.contact.path}
          className="text-sm text-primary underline underline-offset-4 hover:text-primary/80"
        >
          {t("legal.questionsLink")}
        </Link>
      </SectionCard>
    </div>
  );
}
