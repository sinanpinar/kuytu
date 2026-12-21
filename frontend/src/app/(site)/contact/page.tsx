import type { Metadata } from "next";

import { LegalPage } from "@/components/legal/legal-page";
import { t } from "@/lib/i18n";
import { LEGAL_DOCUMENTS } from "@/lib/legal/config";
import { LEGAL_PAGES } from "@/lib/legal/pages";
import { legalPageMetadata } from "@/lib/seo";

const page = LEGAL_PAGES.contact;

export async function generateMetadata(): Promise<Metadata> {
  return legalPageMetadata({
    title: t(page.title),
    description: t(page.description),
    path: page.path,
    published: LEGAL_DOCUMENTS.effective,
    modified: LEGAL_DOCUMENTS.updated,
  });
}

/** Contact — the official mailboxes and the in-app routes that already reach the team. */
export default function ContactPage() {
  return <LegalPage id="contact" />;
}
