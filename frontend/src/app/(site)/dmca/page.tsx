import type { Metadata } from "next";

import { LegalPage } from "@/components/legal/legal-page";
import { t } from "@/lib/i18n";
import { LEGAL_DOCUMENTS } from "@/lib/legal/config";
import { LEGAL_PAGES } from "@/lib/legal/pages";
import { legalPageMetadata } from "@/lib/seo";

const page = LEGAL_PAGES.dmca;

export async function generateMetadata(): Promise<Metadata> {
  return legalPageMetadata({
    title: t(page.title),
    description: t(page.description),
    path: page.path,
    published: LEGAL_DOCUMENTS.effective,
    modified: LEGAL_DOCUMENTS.updated,
  });
}

/** Copyright and DMCA Policy — notices, counter-notices and repeat infringement. */
export default function DmcaPage() {
  return <LegalPage id="dmca" />;
}
