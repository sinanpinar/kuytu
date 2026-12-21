import { LEGAL_CONTACT_KEYS } from "@/lib/legal/config";
import type { LegalContext, LegalDocument, LegalParts } from "@/lib/legal/types";

/**
 * Contact page.
 *
 * The channel list is generated from `operator.json`, so a mailbox that has not been configured is
 * absent instead of broken. When none is configured the page says so plainly and points at the
 * in-app routes, which do reach the team — no address is ever invented.
 */
const CHANNEL_PURPOSE: Readonly<Record<(typeof LEGAL_CONTACT_KEYS)[number], string>> = {
  support: "Accounts, payments, reading problems and moderation questions",
  privacy: "Access, export, correction, erasure and other data-protection requests",
  legal: "Terms, contracts, law-enforcement requests and service of process",
  dmca: "Copyright takedown notices and counter-notices",
  security: "Vulnerability reports and security incidents",
};

const CHANNEL_LABEL: Readonly<Record<(typeof LEGAL_CONTACT_KEYS)[number], string>> = {
  support: "Support",
  privacy: "Privacy requests",
  legal: "Legal notices",
  dmca: "Copyright / DMCA",
  security: "Security disclosure",
};

export const contact = (context: LegalContext): LegalDocument => {
  const channels: LegalParts[] = LEGAL_CONTACT_KEYS.flatMap((key) => {
    const href = context.href(key);
    if (!href) return [];
    return [[{ link: { text: CHANNEL_LABEL[key], href } }, ` — ${CHANNEL_PURPOSE[key]}`]];
  });

  return [
    {
      id: "channels",
      heading: "1. Where to write",
      blocks: [
        ...(channels.length > 0
          ? [
              {
                kind: "paragraph" as const,
                text: [
                  `The mailboxes below are the official channels of ${context.entity.tradingName}. A ` +
                    "message sent to any other address may not be read.",
                ],
              },
              { kind: "list" as const, items: channels },
              {
                kind: "paragraph" as const,
                text:
                  "Write in English. Tell us the account name and, where it applies, the order " +
                  "reference or the story or chapter URL.",
              },
            ]
          : [
              {
                kind: "notice" as const,
                tone: "warning" as const,
                title: "E-mail channels are not published yet",
                text:
                  "No contact mailbox is configured for this deployment, so there is no address to " +
                  "publish. The in-app routes below still work: a report reaches the moderation " +
                  "queue, and data export and account deletion are available from account settings.",
              },
            ]),
      ],
    },
    {
      id: "in-app",
      heading: "2. Reaching us without e-mail",
      blocks: [
        {
          kind: "paragraph",
          text:
            "Several things do not need a message: they are buttons that already reach the team, " +
            "and they carry the record that makes a follow-up possible.",
        },
        {
          kind: "table",
          caption: "In-app routes",
          head: ["What you want to do", "Where"],
          rows: [
            [
              "Report a story or a chapter for breaking the rules",
              "The report control on the story or chapter page — it opens a case in the moderation queue.",
            ],
            [
              "File a copyright complaint",
              [
                "The ",
                { link: { text: "copyright complaint form", href: "/copyright" } },
                " — see the ",
                { link: { text: "Copyright and DMCA Policy", href: context.path("dmca") } },
                " first.",
              ],
            ],
            [
              "Download a copy of your data",
              [
                "Account settings, the ",
                { link: { text: "data export", href: "/account/settings" } },
                " section.",
              ],
            ],
            [
              "Close your account",
              'Account settings, the danger zone. It needs your password and the word "delete".',
            ],
            [
              "Appeal a moderation decision",
              "Reply to the notification, or write to support with the story or chapter reference.",
            ],
          ],
        },
      ],
    },
    {
      id: "what-to-include",
      heading: "3. What to include",
      blocks: [
        {
          kind: "list",
          items: [
            "The account or username the message is about. Never send a password or a session token.",
            "An order reference for anything involving money; it is on the order page and in the confirmation e-mail.",
            "A story or chapter URL for anything involving content, so it can be found without guessing.",
            "What you expected, what happened, and what you want us to do.",
          ],
        },
        {
          kind: "paragraph",
          text:
            "Attachments are read but not always needed. Screenshots of a payment confirm what the " +
            "provider already reports; they never replace that check.",
        },
      ],
    },
    {
      id: "response-times",
      heading: "4. Response times",
      blocks: [
        {
          kind: "table",
          caption: "What to expect",
          head: ["Request", "Target first answer"],
          rows: [
            ["Account access problems and payment questions", "Two working days"],
            ["Data-protection requests", "One month at most, as the law allows"],
            ["Copyright notices", "Within five working days of a complete notice"],
            ["Security reports", "One working day for a report that names an exploitable problem"],
            ["Law-enforcement and legal process", "On receipt, during business hours"],
          ],
        },
        {
          kind: "paragraph",
          text:
            "A copy-pasted mass mailing to every mailbox slows all of them down. Choose the one that " +
            "matches the request.",
        },
      ],
    },
    {
      id: "security",
      heading: "5. Reporting a vulnerability",
      blocks: [
        {
          kind: "paragraph",
          text: context.href("security")
            ? "Send the report to the security mailbox. Include what the flaw lets somebody do, the " +
              "page or endpoint involved, and the steps that reproduce it. Do not test against " +
              "another reader's account, do not download data that is not yours, and give us time " +
              "to fix the problem before you publish it."
            : "There is no security mailbox configured for this deployment yet. Until one is " +
              "published, report a vulnerability to the support channel and mark the message " +
              '"security". Do not test against another reader\'s account, and give us time to fix ' +
              "the problem before you publish it.",
        },
      ],
    },
    {
      id: "postal",
      heading: "6. Operator details",
      blocks: [
        {
          kind: "table",
          caption: "Operator",
          head: ["Item", "Value"],
          rows: [
            ["Trading name", context.entity.tradingName],
            ...(context.entity.legalName ? [["Registered name", context.entity.legalName]] : []),
            ...(context.entity.registrationNumber
              ? [["Registration / VAT", context.entity.registrationNumber]]
              : []),
            ...(context.entity.addressLines.length > 0
              ? [["Registered address", context.entity.addressLines.join(", ")]]
              : []),
            ...(context.entity.jurisdiction ? [["Jurisdiction", context.entity.jurisdiction]] : []),
          ],
        },
        {
          kind: "paragraph",
          text:
            "Where a postal address is required for a legal notice and none is listed above, ask " +
            "through the legal channel before sending anything by post.",
        },
      ],
    },
  ];
};
