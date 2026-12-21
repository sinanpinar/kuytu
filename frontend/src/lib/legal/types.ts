import type { LegalContactKey, LegalEntity } from "@/lib/legal/config";

/**
 * Shape of the legal document set.
 *
 * The prose is structured data rather than JSX so that one renderer owns the typography, the
 * heading ids and the table markup — six documents that hand-rolled their own `<article>` would
 * drift apart immediately. It also keeps the text out of `messages/en.ts`: that catalogue is
 * resolved through `t()` with a literal key at every call site, and a document is not a label.
 * See the ADR recorded in `memory-bank/decisions.md`.
 */
export type LegalPageId = "terms" | "privacy" | "content-rules" | "dmca" | "refunds" | "contact";

/** Inline content: plain text, or a link the sentence has to carry. */
export type LegalInline =
  string | { readonly link: { readonly text: string; readonly href: string } };

/** A run of inline content: plain text mixed with links. */
export type LegalParts = readonly LegalInline[];

/**
 * A string is plain text. The array form mixes plain runs and links, so the common case stays
 * readable in the source and only the sentences that must point somewhere pay for the array.
 */
export type LegalText = string | LegalParts;

export type LegalBlock =
  | { readonly kind: "paragraph"; readonly text: LegalText }
  | { readonly kind: "list"; readonly ordered?: boolean; readonly items: readonly LegalText[] }
  | {
      readonly kind: "table";
      readonly caption: string;
      readonly head: readonly string[];
      readonly rows: readonly (readonly LegalText[])[];
    }
  | {
      readonly kind: "notice";
      readonly tone?: "note" | "warning";
      readonly title: string;
      readonly text: LegalText;
    };

export type LegalSection = {
  /** Anchor id; the table of contents links to it, so it must be stable across versions. */
  readonly id: string;
  readonly heading: string;
  readonly blocks: readonly LegalBlock[];
};

/**
 * What a document may read while it is being built.
 *
 * Documents are functions instead of frozen objects because a clause sometimes has to name the
 * operator or an address, and both are configuration. When a value is absent the document says
 * something else that is still true — it never prints a placeholder.
 */
export type LegalContext = {
  readonly entity: LegalEntity;
  /** `mailto:` target, or `null` while that mailbox is unconfigured. */
  readonly href: (key: LegalContactKey) => string | null;
  /** Path of another legal document, so prose links instead of repeating it. */
  readonly path: (id: LegalPageId) => string;
};

export type LegalDocument = readonly LegalSection[];
