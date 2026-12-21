import type { LegalContext, LegalDocument, LegalPageId } from "@/lib/legal/types";

import { contact } from "@/messages/legal/contact";
import { contentRules } from "@/messages/legal/content-rules";
import { dmca } from "@/messages/legal/dmca";
import { privacy } from "@/messages/legal/privacy";
import { refunds } from "@/messages/legal/refunds";
import { terms } from "@/messages/legal/terms";

/**
 * The document set, one builder per published page.
 *
 * A builder receives the operator context, so text that has to name the operator or an address
 * reads it from configuration instead of hard-coding a company. `Record<LegalPageId, …>` makes a
 * missing document a type error, which is why a seventh page cannot be routed without its text.
 */
export type DocumentBuilder = (context: LegalContext) => LegalDocument;

export const documents: Readonly<Record<LegalPageId, DocumentBuilder>> = {
  terms,
  privacy,
  "content-rules": contentRules,
  dmca,
  refunds,
  contact,
};
