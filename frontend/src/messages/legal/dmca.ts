import type { LegalContext, LegalDocument } from "@/lib/legal/types";

/**
 * Copyright and DMCA Policy.
 *
 * The takedown path mirrors the moderation service: a report of kind `copyright` opens at `open`,
 * moves to `reviewing`, and closes as `takedown` (which unpublishes the target) or `dismissed`.
 * Copyright reports are always routed to a human — the automation rules force it — and the
 * reporter's details are redacted before any automated component reads one.
 */
export const dmca = (context: LegalContext): LegalDocument => {
  const mailbox = context.href("dmca");

  return [
    {
      id: "our-position",
      heading: "1. Our position",
      blocks: [
        {
          kind: "paragraph",
          text:
            "We host fiction written by our users. We do not check every submission against every " +
            "rightsholder, and we do not claim ownership of what authors publish. When a valid " +
            "copyright complaint arrives we act on it quickly, and we terminate accounts that " +
            "infringe repeatedly.",
        },
        {
          kind: "paragraph",
          text:
            "This page explains how to send a notice, what has to be in it, what we do with it, and " +
            "how an author can respond when their work is removed.",
        },
      ],
    },
    {
      id: "report-a-notice",
      heading: "2. How to report infringement",
      blocks: [
        {
          kind: "paragraph",
          text: [
            "There are two ways to reach us. The ",
            { link: { text: "copyright complaint form", href: "/copyright" } },
            " files a notice directly into the moderation queue and needs a signed-in account. If " +
              "you do not have an account, or you are acting for a rightsholder who does not want " +
              "one, send the same information as an e-mail.",
          ],
        },
        ...(mailbox
          ? [
              {
                kind: "paragraph" as const,
                text: [
                  "Copyright mailbox: ",
                  { link: { text: "the designated contact", href: mailbox } },
                  '. Put "DMCA notice" in the subject line.',
                ],
              },
            ]
          : []),
        {
          kind: "notice",
          tone: "note",
          title: "You do not need an account to send a notice",
          text:
            "A rightsholder who has never signed up can file one, and the form accepts a notice " +
            "without a session. Signing in first is still useful: the notice is then attached to your " +
            "account, which is how a repeat notice is recognised and how we can reach you about it. " +
            "Either way, nothing about the person who filed a notice is shown to the author whose " +
            "work was removed.",
        },
      ],
    },
    {
      id: "notice-requirements",
      heading: "3. What a notice must contain",
      blocks: [
        {
          kind: "paragraph",
          text:
            "A notice we can act on identifies the work, identifies what infringes it, and carries " +
            "your statement under penalty of perjury. In the United States this is 17 U.S.C. " +
            "§512(c)(3); elsewhere it is the same six points.",
        },
        {
          kind: "list",
          ordered: true,
          items: [
            "Your physical or electronic signature — typing your full name in the signature field is enough.",
            "Identification of the copyrighted work you say has been infringed. If one notice covers several works on this site, list them.",
            "Identification of the material you want removed, precise enough for us to find it: the story or chapter URL, or the numeric story or chapter id, and its title.",
            "Your full name, postal address, telephone number and e-mail address, so we can contact you.",
            "A statement that you have a good-faith belief that the use is not authorised by the copyright owner, its agent or the law.",
            "A statement that the information in the notice is accurate and, under penalty of perjury, that you are the owner or are authorised to act for the owner.",
          ],
        },
        {
          kind: "paragraph",
          text:
            "An incomplete notice is answered with a request for what is missing instead of a " +
            "takedown. Send it in English so it can be reviewed without translation.",
        },
      ],
    },
    {
      id: "what-we-do",
      heading: "4. What happens to a notice",
      blocks: [
        {
          kind: "list",
          ordered: true,
          items: [
            'The notice opens a case and moves to "reviewing". Copyright reports are always sent to a human; no automated reviewer decides one.',
            'A moderator compares the notice with the reported work. If the notice is complete and the claim holds, the case closes as "takedown" and the story or chapter is unpublished — immediately gone from the catalogue and from the reader.',
            "The author is told that the work was removed and why. The identity of the reporter is not revealed to the author.",
            'If the notice is incomplete, or the claim is plainly about content the reporter does not own, the case closes as "dismissed" and the work stays up.',
            "The notice and the decision are kept as a record, which is how repeated infringement by the same account is recognised.",
          ],
        },
        {
          kind: "paragraph",
          text:
            "A takedown is not a finding of guilt in a court. It is the platform taking down material " +
            "while a dispute exists, which is what the safe-harbour process expects.",
        },
      ],
    },
    {
      id: "counter-notice",
      heading: "5. If your work was removed",
      blocks: [
        {
          kind: "paragraph",
          text:
            "An author whose work was removed may send a counter-notice. It has to be a statement the " +
            "author is willing to stand behind, in a court if it comes to that.",
        },
        {
          kind: "list",
          ordered: true,
          items: [
            "Your physical or electronic signature.",
            "Identification of the material that was removed and where it appeared before removal.",
            "A statement under penalty of perjury that you have a good-faith belief the material was removed by mistake or misidentification.",
            "Your full name, postal address and telephone number, and a statement that you consent to the jurisdiction of a competent court where the rightsholder is located, and that you will accept service of process from them.",
          ],
        },
        {
          kind: "paragraph",
          text: [
            "Send the counter-notice through the ",
            { link: { text: "contact page", href: context.path("contact") } },
            context.href("dmca")
              ? " to the copyright mailbox"
              : " to the legal mailbox once it is published",
            ". We pass a complete counter-notice to the original reporter, and the work can be " +
              "restored if they do not show that they have started a legal action within the window " +
              "the law gives them. Restoration is a decision, not an automatic switch.",
          ],
        },
      ],
    },
    {
      id: "repeat-infringers",
      heading: "6. Repeat infringers",
      blocks: [
        {
          kind: "paragraph",
          text:
            "An account that is the subject of repeated valid takedowns is closed. Repeated " +
            "infringement is counted per account, not per story, and a new account created to " +
            "continue after a closure is closed on sight. Authors with a single disputed takedown are " +
            "not affected by this rule.",
        },
      ],
    },
    {
      id: "misrepresentation",
      heading: "7. False notices and false counter-notices",
      blocks: [
        {
          kind: "paragraph",
          text:
            "A notice or counter-notice that knowingly misrepresents the facts can make the sender " +
            "liable for damages, including costs and legal fees, under 17 U.S.C. §512(f) or the " +
            "equivalent where they are. A copyright complaint filed to silence a critic or remove a " +
            "story somebody dislikes is a breach of these policies and is handled as harassment.",
        },
        {
          kind: "paragraph",
          text:
            "Consider whether the use is permitted before you send a notice: a short quotation, a " +
            "parody or a review may be lawful even when it quotes the original.",
        },
      ],
    },
    {
      id: "contact",
      heading: "8. Contact",
      blocks: [
        {
          kind: "paragraph",
          text: [
            "Anything else about this policy — a question before you file, a request for the status " +
              "of a notice, a legal service of process — goes to the ",
            { link: { text: "contact page", href: context.path("contact") } },
            ".",
          ],
        },
        ...(context.entity.addressLines.length > 0
          ? [
              {
                kind: "paragraph" as const,
                text: `Postal address for notices: ${context.entity.legalName ?? context.entity.tradingName}, ${context.entity.addressLines.join(", ")}.`,
              },
            ]
          : []),
      ],
    },
  ];
};
