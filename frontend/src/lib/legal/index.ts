/**
 * The legal surface: identity, contact channels, document metadata and the page registry.
 *
 * Import from `@/lib/legal` so a page never has to know that identity lives in `operator.json`
 * while the prose lives in `@/messages/legal`.
 */
export {
  LEGAL_CONTACT_KEYS,
  LEGAL_CONTACTS,
  LEGAL_DOCUMENTS,
  LEGAL_ENTITY,
  availableContacts,
  contactHref,
  type LegalContact,
  type LegalContactKey,
  type LegalContacts,
  type LegalEntity,
} from "@/lib/legal/config";
export {
  LEGAL_PAGES,
  LEGAL_PAGE_ORDER,
  legalDocument,
  legalPath,
  relatedPages,
  type LegalPage,
} from "@/lib/legal/pages";
export type {
  LegalBlock,
  LegalContext,
  LegalDocument,
  LegalInline,
  LegalPageId,
  LegalSection,
  LegalText,
} from "@/lib/legal/types";
