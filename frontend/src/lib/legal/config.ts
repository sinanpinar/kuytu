import raw from "@/lib/legal/operator.json";
import { t } from "@/lib/i18n";

/**
 * Operator identity and contact channels for every legal page.
 *
 * The values live in `operator.json` next to this file — one block, one place — because they are
 * deployment facts, not copy: the same code serves different operators. This module only adds the
 * type, the product-level defaults and the published document metadata.
 *
 * **A missing value is not a placeholder.** Every consumer omits what it cannot fill: an empty
 * address block renders nothing, a contact channel without an address is not listed, and a clause
 * that would have to name a jurisdiction falls back to a neutral sentence that is still true.
 * Nothing on a published page ever reads "TBD", "TODO" or "example.com".
 */
export const LEGAL_CONTACT_KEYS = ["support", "privacy", "legal", "dmca", "security"] as const;

export type LegalContactKey = (typeof LEGAL_CONTACT_KEYS)[number];

export type LegalEntity = {
  /** The name the product is sold under. Always present; it comes from the message catalogue. */
  tradingName: string;
  /** Registered company or sole-trader name; `null` until the operator records it. */
  legalName: string | null;
  /** Registered address, one line per entry; an empty array hides the block. */
  addressLines: readonly string[];
  /** Country or state whose courts and consumer rules apply. */
  jurisdiction: string | null;
  /** Law that governs the Terms; `null` selects the neutral clause. */
  governingLaw: string | null;
  /** Company registration, VAT or equivalent identifier. */
  registrationNumber: string | null;
};

export type LegalContact = {
  /** A monitored mailbox, or `null` when the channel does not exist yet. */
  email: string | null;
};

export type LegalContacts = Readonly<Record<LegalContactKey, LegalContact>>;

export const LEGAL_ENTITY: LegalEntity = {
  tradingName: t("app.name"),
  legalName: raw.entity.legalName,
  addressLines: raw.entity.addressLines,
  jurisdiction: raw.entity.jurisdiction,
  governingLaw: raw.entity.governingLaw,
  registrationNumber: raw.entity.registrationNumber,
};

export const LEGAL_CONTACTS: LegalContacts = {
  support: { email: raw.contacts.support.email },
  privacy: { email: raw.contacts.privacy.email },
  legal: { email: raw.contacts.legal.email },
  dmca: { email: raw.contacts.dmca.email },
  security: { email: raw.contacts.security.email },
};

/**
 * The published version of the document set.
 *
 * `version` **must** equal the value the registration path stores when a client sends none:
 * `DEFAULT_TERMS_VERSION` in `backend/crates/kuytu-api/src/service/registration.rs`. A mismatch
 * would make a stored acceptance point at a document that was never published. `effective` and
 * `updated` are ISO dates typed as literals on purpose: reading the clock inside a render is an
 * unstable value that Cache Components refuses (the footer year is cached for the same reason).
 */
export const LEGAL_DOCUMENTS = {
  version: "1.2.0",
  effective: "2026-11-17",
  updated: "2026-11-17",
} as const;

/** Channels that actually have a mailbox, in the order they are listed. */
export function availableContacts(): LegalContactKey[] {
  return LEGAL_CONTACT_KEYS.filter((key) => LEGAL_CONTACTS[key].email !== null);
}

/** `mailto:` target for a channel, or `null` when the mailbox is not configured. */
export function contactHref(key: LegalContactKey): string | null {
  const email = LEGAL_CONTACTS[key].email;
  return email ? `mailto:${email}` : null;
}
