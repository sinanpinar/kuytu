import type { Metadata } from "next";

import { LegalPage } from "@/components/legal/legal-page";
import { t } from "@/lib/i18n";
import { LEGAL_DOCUMENTS } from "@/lib/legal/config";
import { LEGAL_PAGES } from "@/lib/legal/pages";
import { legalPageMetadata } from "@/lib/seo";

const page = LEGAL_PAGES.terms;

export async function generateMetadata(): Promise<Metadata> {
  return legalPageMetadata({
    title: t(page.title),
    description: t(page.description),
    path: page.path,
    published: LEGAL_DOCUMENTS.effective,
    modified: LEGAL_DOCUMENTS.updated,
  });
}

/** Terms of Service — the agreement every account accepts at sign-up. */
export default function TermsPage() {
  return <LegalPage id="terms" />;
}
