import type { MessagePath } from "@/lib/i18n";

import { contactHref, LEGAL_ENTITY } from "@/lib/legal/config";
import type { LegalContext, LegalDocument, LegalPageId } from "@/lib/legal/types";
import { documents } from "@/messages/legal";

/**
 * The six legal documents, in footer order.
 *
 * Every entry is indexable: these are public pages that a reader, a payment provider or a
 * regulator has to be able to find without signing in. The paths are flat and stable so a link
 * in an e-mail or a contract keeps working.
 */
export type LegalPage = {
  readonly id: LegalPageId;
  readonly path: string;
  /** Short label: footer column, "related documents" list. */
  readonly label: MessagePath;
  /** `<h1>` and the document title. */
  readonly title: MessagePath;
  readonly description: MessagePath;
  /** Sitemap priority; legal pages rank below the catalogue but are not buried. */
  readonly priority: number;
};

export const LEGAL_PAGE_ORDER: readonly LegalPageId[] = [
  "terms",
  "privacy",
  "content-rules",
  "dmca",
  "refunds",
  "contact",
];

export const LEGAL_PAGES: Readonly<Record<LegalPageId, LegalPage>> = {
  terms: {
    id: "terms",
    path: "/terms",
    label: "legal.pages.terms.label",
    title: "legal.pages.terms.title",
    description: "legal.pages.terms.description",
    priority: 0.4,
  },
  privacy: {
    id: "privacy",
    path: "/privacy",
    label: "legal.pages.privacy.label",
    title: "legal.pages.privacy.title",
    description: "legal.pages.privacy.description",
    priority: 0.4,
  },
  "content-rules": {
    id: "content-rules",
    path: "/content-rules",
    label: "legal.pages.contentRules.label",
    title: "legal.pages.contentRules.title",
    description: "legal.pages.contentRules.description",
    priority: 0.4,
  },
  dmca: {
    id: "dmca",
    path: "/dmca",
    label: "legal.pages.dmca.label",
    title: "legal.pages.dmca.title",
    description: "legal.pages.dmca.description",
    priority: 0.4,
  },
  refunds: {
    id: "refunds",
    path: "/refunds",
    label: "legal.pages.refunds.label",
    title: "legal.pages.refunds.title",
    description: "legal.pages.refunds.description",
    priority: 0.4,
  },
  contact: {
    id: "contact",
    path: "/contact",
    label: "legal.pages.contact.label",
    title: "legal.pages.contact.title",
    description: "legal.pages.contact.description",
    priority: 0.3,
  },
};

export function legalPath(id: LegalPageId): string {
  return LEGAL_PAGES[id].path;
}

/** The other five documents, for the cross-links under every page. */
export function relatedPages(id: LegalPageId): LegalPage[] {
  return LEGAL_PAGE_ORDER.filter((other) => other !== id).map((other) => LEGAL_PAGES[other]);
}

/**
 * Build one document.
 *
 * The context is assembled here rather than inside a document so that a document cannot reach
 * for anything it was not given: identity, contact mailboxes and sibling paths are all it sees.
 */
export function legalDocument(id: LegalPageId): LegalDocument {
  const context: LegalContext = {
    entity: LEGAL_ENTITY,
    href: contactHref,
    path: legalPath,
  };
  return documents[id](context);
}
