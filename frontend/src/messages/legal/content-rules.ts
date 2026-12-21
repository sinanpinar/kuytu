import type { LegalContext, LegalDocument } from "@/lib/legal/types";

/**
 * Content Rules.
 *
 * The prohibitions are the ones the platform has to enforce by law plus the ones its taxonomy and
 * moderation actually encode: copyright takedowns unpublish the target, AI generation is flagged,
 * and every story is reviewed before publication. Nothing here bans a story the catalogue openly
 * publishes.
 */
export const contentRules = (context: LegalContext): LegalDocument => [
  {
    id: "who-may-use",
    heading: "1. Who may use this platform",
    blocks: [
      {
        kind: "paragraph",
        text:
          "You must have the legal capacity to accept these rules where you live. Every account " +
          "holder is responsible for what they publish and for the way they treat other people on " +
          "the platform.",
      },
      {
        kind: "notice",
        tone: "warning",
        title: "No illegal content, in any form",
        text:
          "Content that is illegal where the reader is — or that harms a real person — is " +
          "prohibited. There is no warning, no tag and no private collection that makes it " +
          "acceptable. An account that posts it is banned, its content is removed and, where the " +
          "law requires it, the matter is reported to the authorities.",
      },
    ],
  },
  {
    id: "what-you-may-publish",
    heading: "2. What this platform publishes",
    blocks: [
      {
        kind: "paragraph",
        text:
          "Serialised fiction is the point of the site: fantasy, science fiction, mystery, " +
          "romance, historical and literary work, adventure, horror, humor and everything in " +
          "between are welcome. Dark, uncomfortable and morally complicated stories belong here " +
          "too. Being offended is not a reason to report a story.",
      },
      {
        kind: "paragraph",
        text:
          "What separates a story from a violation is honesty inside the work and outside it. Tag " +
          "the work accurately, do not present fiction as a real event, and do not use fiction " +
          "to reach a real person.",
      },
    ],
  },
  {
    id: "characters-and-honesty",
    heading: "3. Characters and the boundary of fiction",
    blocks: [
      {
        kind: "list",
        items: [
          "Keep the story clearly framed as fiction. Do not present an invented account as a verifiable fact about a real person.",
          "A text that celebrates or instructs real-world violence against a real person is prohibited, however it is framed.",
          "Do not use the report control to silence a story you simply dislike; reports are for rules.",
        ],
      },
    ],
  },
  {
    id: "prohibited-content",
    heading: "4. Prohibited content",
    blocks: [
      {
        kind: "paragraph",
        text: "The following is removed on sight and can end the account immediately:",
      },
      {
        kind: "table",
        caption: "Prohibited content",
        head: ["Category", "What it means here"],
        rows: [
          [
            "Content that is illegal",
            "Material whose publication or possession is unlawful, including anything that exploits or endangers a child.",
          ],
          [
            "Non-consensual material about real people",
            "Real, identifiable people in content they did not consent to: private information shared without permission, fabricated or altered imagery of them, revenge material, hidden recordings.",
          ],
          [
            "Violence and threats",
            "Threats against a real person, instructions for harming somebody, and content that glorifies real-world mass violence or terrorism.",
          ],
          [
            "Hate and harassment",
            "Attacks on a person or group by race, ethnicity, religion, disability, sex, gender identity or sexual orientation; targeted harassment; doxxing of any person.",
          ],
          [
            "Illegal goods and services",
            "Advertising or arranging weapons, drugs, stolen data or anything else that is illegal where the reader is.",
          ],
          [
            "Fraud and malware",
            "Phishing, scam offers, malware, and links whose only purpose is to take money or credentials.",
          ],
          [
            "Impersonation",
            "Presenting yourself as another person, a staff member or a moderator.",
          ],
        ],
      },
      {
        kind: "paragraph",
        text:
          "Where content sits between allowed and prohibited — an ambiguous claim, a real-sounding " +
          "confession about a named person — a moderator decides, and the decision is recorded with " +
          "its reasoning. A tag never cures prohibited content.",
      },
    ],
  },
  {
    id: "tags-and-metadata",
    heading: "5. Tags, categories and honesty",
    blocks: [
      {
        kind: "list",
        items: [
          "Pick the categories that describe the work. A reader filters with them, and a misleading tag is itself a moderation problem.",
          "Mark a work as AI-generated when a generator wrote it. The platform carries the flag on the story and shows it to readers; hiding it is a breach.",
          "A title, description or preview must not promise content the work does not contain, and must not use a prohibited theme to attract readers.",
          "Do not use the taxonomy to route around a prohibition. Renaming something does not change what it is.",
        ],
      },
    ],
  },
  {
    id: "reporting",
    heading: "6. Reporting something",
    blocks: [
      {
        kind: "paragraph",
        text: [
          "Use the report control on the story or chapter you are reading; it files a report with " +
            "the moderator queue. A content or error report needs a signed-in account, which is " +
            "what keeps the queue usable; a copyright complaint does not. For one, use the ",
          { link: { text: "copyright complaint", href: "/copyright" } },
          " form and read the ",
          { link: { text: "Copyright and DMCA Policy", href: context.path("dmca") } },
          " first.",
        ],
      },
      {
        kind: "paragraph",
        text:
          "Reports are for rules, not for taste. Filing knowingly false or mass reports to silence " +
          "an author is a breach of these rules and is handled as harassment.",
      },
    ],
  },
  {
    id: "enforcement",
    heading: "7. How enforcement works",
    blocks: [
      {
        kind: "paragraph",
        text:
          "A story is reviewed before it is published, and content can be reported or re-reviewed " +
          "afterwards. The reviewer records a decision with a note, so the next moderator — and you, " +
          "if you ask — can see why.",
      },
      {
        kind: "table",
        caption: "What a decision can be",
        head: ["Decision", "Effect"],
        rows: [
          ["Approved", "The work becomes or stays public."],
          [
            "Rejected",
            "The work stays unpublished; the author is told why and may revise it and resubmit.",
          ],
          [
            "Unpublished",
            "A published work is taken down. A copyright takedown also unpublishes the target.",
          ],
          [
            "Sanction",
            "The account is warned, suspended or banned, depending on severity and history.",
          ],
          [
            "Dismissed",
            "A report is closed with no action; the reporter is not told who decided what.",
          ],
        ],
      },
      {
        kind: "paragraph",
        text:
          "Sanctions escalate with intent and history. Content that has to be removed for legal " +
          "reasons does not go back up because the author disagrees.",
      },
    ],
  },
  {
    id: "appeals",
    heading: "8. Appeals and questions",
    blocks: [
      {
        kind: "paragraph",
        text: [
          "If you think a decision was wrong, reply to the notification or use the ",
          { link: { text: "contact page", href: context.path("contact") } },
          ". A different reviewer looks at it. An appeal is a request for a second look, not a " +
            "demand that the outcome changes, and repeated appeals about the same decision will not " +
            "be answered indefinitely.",
        ],
      },
      {
        kind: "paragraph",
        text:
          "Nothing in these rules requires you to read something you do not want to read. Filter " +
          "with the categories and tags, and use your library instead of the front page if the " +
          "catalogue is not what you came for.",
      },
    ],
  },
];
