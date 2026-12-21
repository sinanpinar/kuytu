import type { LegalContext, LegalDocument } from "@/lib/legal/types";

/**
 * Terms of Service.
 *
 * Every operational claim here is checkable in the repository: the two-step sign-up (ADR-020), the
 * deletion grace window (`ACCOUNT_DELETION_GRACE_DAYS`, default 30 days, coins forfeited), the
 * moderation queue with its four automation modes, the coin ledger, and the copyright takedown
 * that unpublishes a story. Nothing is promised that the code does not do.
 */
export const terms = (context: LegalContext): LegalDocument => [
  {
    id: "who-we-are",
    heading: "1. Who we are",
    blocks: [
      {
        kind: "paragraph",
        text:
          `${context.entity.tradingName} is a publishing platform for serialised text ` +
          "fiction. Readers discover stories, follow authors and unlock chapters with coins; " +
          "authors publish their work and earn from it. The service is a website, and the whole " +
          "agreement between you and us is this document plus the policies it links to.",
      },
      {
        kind: "paragraph",
        text: context.entity.legalName
          ? `The service is operated by ${context.entity.legalName}.`
          : "The service is operated by the team that publishes it under the name above.",
      },
      {
        kind: "paragraph",
        text: [
          "The documents that form the agreement are the ",
          { link: { text: "Terms of Service", href: context.path("terms") } },
          ", the ",
          { link: { text: "Privacy Policy", href: context.path("privacy") } },
          ", the ",
          { link: { text: "Content Rules", href: context.path("content-rules") } },
          ", the ",
          { link: { text: "Copyright and DMCA Policy", href: context.path("dmca") } },
          " and the ",
          { link: { text: "Refund and Payment Policy", href: context.path("refunds") } },
          ".",
        ],
      },
    ],
  },
  {
    id: "acceptance",
    heading: "2. Accepting these Terms",
    blocks: [
      {
        kind: "paragraph",
        text:
          "You accept these Terms by creating an account. The sign-up form records the version " +
          "you accepted and the moment you accepted it, and the account cannot be created while " +
          "the box is unticked. If you do not accept them, do not create an account and do not " +
          "use the service.",
      },
      {
        kind: "paragraph",
        text:
          "If you use the service on behalf of somebody else, you confirm that you are allowed to " +
          "accept these Terms for them.",
      },
    ],
  },
  {
    id: "eligibility",
    heading: "3. Eligibility",
    blocks: [
      {
        kind: "paragraph",
        text:
          "You must have the legal capacity to enter into this agreement where you live and be " +
          "old enough to use this service under the law that applies to you. You are responsible " +
          "for knowing what is legal where you are.",
      },
      {
        kind: "paragraph",
        text:
          "Access may be restricted or unavailable in countries where publishing or reading this " +
          "material is unlawful.",
      },
    ],
  },
  {
    id: "your-account",
    heading: "4. Your account",
    blocks: [
      {
        kind: "paragraph",
        text:
          "One person, one account. Do not share your credentials, sell your account or create " +
          "accounts to evade a sanction. You are responsible for everything done through your " +
          "account while your session is active.",
      },
      {
        kind: "list",
        items: [
          "Your password must be at least 8 characters and mix upper case, lower case, digits and a special character. It is stored only as a bcrypt hash.",
          "Sign-up is confirmed by a six-digit code mailed to the address you entered. Until that code is confirmed, no account exists — an abandoned form holds nothing.",
          'Sessions are held in httpOnly cookies. Signing out ends the current session; "sign out everywhere" ends all of them, and changing your password ends every session except the one making the change.',
          "Keep your e-mail address current: it is how you recover access and how we reach you about moderation decisions.",
        ],
      },
    ],
  },
  {
    id: "acceptable-use",
    heading: "5. Acceptable use",
    blocks: [
      {
        kind: "paragraph",
        text: [
          "You must follow the ",
          { link: { text: "Content Rules", href: context.path("content-rules") } },
          " when you publish or comment, and the rules in this section when you use the platform " +
            "in any other way.",
        ],
      },
      {
        kind: "list",
        items: [
          "Do not break the law, and do not use the service to plan, threaten or carry out harm.",
          "Do not attempt to access an account, a payment record or a staff area you were not given access to.",
          "Do not scrape, crawl or automate the service beyond what robots.txt allows, and do not place load on it that is disproportionate to normal reading.",
          "Do not probe, overload, reverse engineer or bypass the security controls or rate limits.",
          "Do not use the service to distribute malware, phishing or spam, and do not advertise unrelated commercial offers.",
          "Do not resell, sublicense or redistribute the service or the content of other users.",
        ],
      },
      {
        kind: "paragraph",
        text:
          "We may rate-limit or block traffic that endangers the service. A security problem you " +
          "find should be reported privately before it is disclosed.",
      },
    ],
  },
  {
    id: "your-content",
    heading: "6. Stories, chapters and other content you post",
    blocks: [
      {
        kind: "paragraph",
        text:
          "You keep the copyright in what you write. By publishing it here you give us a " +
          "worldwide, non-exclusive, royalty-free licence to store, reproduce, display and " +
          "distribute it on and through the service, to create the technical copies that serving a " +
          "page requires, and to show excerpts in previews, listings and search results. The " +
          "licence lasts while the work is published and for as long as we need it to keep " +
          "backups and legal records afterwards. It does not let us sell your work to a third " +
          "party or publish it anywhere other than this service.",
      },
      {
        kind: "paragraph",
        text:
          "You confirm that you wrote the work or otherwise hold the rights needed to publish it, " +
          "that it does not infringe anyone's copyright, trade mark or privacy, and that everyone " +
          "identifiable in it has consented to how they appear. Fiction is fiction: a first-person " +
          'confession still has to be either true or presented as fiction, and a "true story" ' +
          "label must be honest.",
      },
      {
        kind: "paragraph",
        text: [
          "You are responsible for your content. We moderate it before and after publication, and " +
            "we may remove it. Publishing does not mean we endorse it. If a work is reported, see " +
            "the ",
          { link: { text: "Content Rules", href: context.path("content-rules") } },
          " for what happens next.",
        ],
      },
      {
        kind: "paragraph",
        text:
          "Deleting a story removes it from the catalogue. Copies in backups age out on our " +
          "retention schedule, and a record that a moderation decision was taken is kept.",
      },
    ],
  },
  {
    id: "ai-content",
    heading: "7. AI-assisted generation",
    blocks: [
      {
        kind: "paragraph",
        text:
          "An author may ask the platform to draft a serialised story from a brief. The feature is " +
          "paid in coins and charged once, before generation starts. The result is delivered to " +
          "your studio as ordinary chapters, marked as AI-generated, and it is still your " +
          "responsibility: you must review it, and the Content Rules apply to it exactly as they " +
          "apply to anything you type yourself.",
      },
      {
        kind: "paragraph",
        text: [
          "If generation fails, stops short or is cancelled before it starts, the coins for the " +
            "undelivered part are returned to your balance automatically. That mechanism, and what " +
            "it does not cover, is described in the ",
          { link: { text: "Refund and Payment Policy", href: context.path("refunds") } },
          ".",
        ],
      },
    ],
  },
  {
    id: "coins-and-subscriptions",
    heading: "8. Coins, orders and subscriptions",
    blocks: [
      {
        kind: "paragraph",
        text:
          "Coins are prepaid credits inside the platform. They are not money, they carry no " +
          "interest, they cannot be transferred to another account, withdrawn or exchanged back " +
          "for cash, and they have no value outside the service. A coin balance is a licence to " +
          "use the features priced in coins: unlocking a chapter, subscribing to a plan, tipping " +
          "an author or running an AI generation.",
      },
      {
        kind: "list",
        items: [
          "Prices are shown in the settlement currency and converted to coins by the platform; the amount of coins you receive is stated before you pay.",
          "Payments are handled by a third-party provider on its own hosted page. We never see your card or wallet credentials.",
          "An order moves through created, pending, processing, paid, expired or failed. Coins are credited only when the provider confirms the payment.",
          "A payment that arrives short, late or in an unexpected amount is flagged for review instead of being delivered automatically.",
          "Plans are bought with coins and run for the period the plan describes. The platform does not charge a stored payment method on its own and does not renew a plan automatically; you buy the next period yourself.",
        ],
      },
      {
        kind: "paragraph",
        text: [
          "Refunds, including the limits that crypto payments impose, are governed by the ",
          { link: { text: "Refund and Payment Policy", href: context.path("refunds") } },
          ".",
        ],
      },
    ],
  },
  {
    id: "authors-and-earnings",
    heading: "9. Authors and earnings",
    blocks: [
      {
        kind: "paragraph",
        text:
          "An author account can be requested from an existing account; publishing rights are " +
          "granted by the platform and can be withdrawn for a breach of these Terms. Authors see " +
          "the coins their work has earned, request a payout once the balance reaches the minimum " +
          "stated in the earnings area, and receive the transfer outside the platform. A payout " +
          "request does not change the coin balance until an operator approves it, and it may be " +
          "rejected or returned as failed.",
      },
      {
        kind: "paragraph",
        text:
          "You are responsible for the taxes that apply to what you earn, and for giving the " +
          "payment details an operator needs to send a transfer. Fraudulent earnings — for " +
          "example coins moved between accounts you control — may be reversed.",
      },
    ],
  },
  {
    id: "moderation",
    heading: "10. Moderation and enforcement",
    blocks: [
      {
        kind: "paragraph",
        text: [
          "Every story enters a review queue before it becomes public. Reviews may be made by a " +
            "human moderator or, depending on the mode the platform is running in, assisted by an " +
            "automated reviewer that recommends or — in its most permissive mode — records the " +
            "decision. A human can always reopen a case that automation decided. The rules that " +
            "are applied are in the ",
          { link: { text: "Content Rules", href: context.path("content-rules") } },
          ".",
        ],
      },
      {
        kind: "list",
        items: [
          "A decision is explained in the reviewer's note. Where an automated reviewer made the call, the case keeps the machine's verdict next to the human one so disagreements stay visible.",
          "Sanctions escalate: a rejected submission, then a suspension, then a ban. Severe cases — content that is illegal or harmful — end at a ban immediately.",
          "A shadow ban hides an account's content from other readers without announcing it. It is used where announcing the measure would help somebody evade it.",
          "Staff actions against an account are recorded in an audit log, and you can ask about them through the contact channel.",
        ],
      },
    ],
  },
  {
    id: "copyright",
    heading: "11. Copyright complaints",
    blocks: [
      {
        kind: "paragraph",
        text: [
          "We respond to copyright complaints. A valid takedown notice that a moderator upholds " +
            "removes the named work from publication, and repeated infringement ends the account. " +
            "The notice requirements, the counter-notice route and the designated contact are on " +
            "the ",
          { link: { text: "Copyright and DMCA Policy", href: context.path("dmca") } },
          " page; the complaint form itself is the ",
          { link: { text: "copyright complaint", href: "/copyright" } },
          " screen.",
        ],
      },
      {
        kind: "paragraph",
        text:
          "A knowingly false complaint is itself a breach of these Terms. Do not use the copyright " +
          "route to remove content you merely dislike.",
      },
    ],
  },
  {
    id: "third-parties",
    heading: "12. Third-party services",
    blocks: [
      {
        kind: "paragraph",
        text: [
          "Payments are processed by an external provider and e-mail is delivered through a mail " +
            "relay; both are described in the ",
          { link: { text: "Privacy Policy", href: context.path("privacy") } },
          ". Those services have their own terms and their availability is outside our control. A " +
            "link to a third-party site is not an endorsement, and we are not responsible for what " +
            "it publishes.",
        ],
      },
    ],
  },
  {
    id: "availability",
    heading: "13. Availability and changes to the service",
    blocks: [
      {
        kind: "paragraph",
        text:
          "The service is provided as it is. We may add, change or retire features, and we may " +
          "take the service offline for maintenance without notice where the alternative is worse. " +
          "We do not guarantee uninterrupted availability, and we do not guarantee that a story, a " +
          "comment or a draft will be preserved forever — keep your own copy of your work.",
      },
    ],
  },
  {
    id: "disclaimers",
    heading: "14. Disclaimers",
    blocks: [
      {
        kind: "paragraph",
        text:
          "The service is offered without warranties of any kind, express or implied, including " +
          "merchantability, fitness for a particular purpose and non-infringement, to the extent " +
          "the law allows. Nothing here excludes a warranty or right that cannot be excluded under " +
          "the consumer law that applies to you.",
      },
      {
        kind: "paragraph",
        text:
          "The fiction published here is fiction. It is not advice, and reading it does not create " +
          "any relationship between you and an author beyond the terms of this service.",
      },
    ],
  },
  {
    id: "liability",
    heading: "15. Limitation of liability",
    blocks: [
      {
        kind: "paragraph",
        text:
          "To the extent the law allows, we are not liable for indirect, incidental, special or " +
          "consequential loss, nor for lost profits, lost data or lost goodwill, arising out of " +
          "your use of the service. Where liability cannot be excluded, our total liability for a " +
          "claim is limited to the amount you paid us in the three months before the event that " +
          "gave rise to it.",
      },
      {
        kind: "paragraph",
        text:
          "Nothing in this section limits liability for death or personal injury caused by " +
          "negligence, for fraud, or for anything else that cannot lawfully be limited.",
      },
    ],
  },
  {
    id: "indemnity",
    heading: "16. Indemnity",
    blocks: [
      {
        kind: "paragraph",
        text:
          "You will cover us for the reasonable cost of a claim brought by a third party because " +
          "of content you published, your breach of these Terms or your misuse of the service. We " +
          "will tell you about such a claim and let you take part in the defence.",
      },
    ],
  },
  {
    id: "termination",
    heading: "17. Ending your account",
    blocks: [
      {
        kind: "paragraph",
        text:
          "You can close your account at any time from account settings. Closing it requires your " +
          'password and the word "delete", ends every session immediately and unpublishes your ' +
          "stories. The account is then anonymised after a grace window — 30 days by default — " +
          "during which support can still help you if you change your mind.",
      },
      {
        kind: "notice",
        tone: "warning",
        title: "Coins are not returned when an account is deleted",
        text:
          "A closing account keeps its coin balance until it is anonymised, and that balance is " +
          "never transferred or refunded. Spend it, or accept the loss, before you close the " +
          "account.",
      },
      {
        kind: "paragraph",
        text:
          "We may suspend or close an account that breaches these Terms. Where an account is " +
          "closed for a breach, the remaining balance is treated the same way: it is not refunded. " +
          "Content that had to be removed for legal reasons, and the audit record of the decision, " +
          "are kept as long as the law requires.",
      },
    ],
  },
  {
    id: "changes",
    heading: "18. Changes to these Terms",
    blocks: [
      {
        kind: "paragraph",
        text:
          "When these Terms change, this page is republished with a new version number and a new " +
          "effective date. A material change is announced inside the service before it takes " +
          "effect. Continuing to use the service after the effective date means you accept the new " +
          "version; if you do not, close your account.",
      },
      {
        kind: "paragraph",
        text:
          "The version you accepted at sign-up is stored with your account, so the exact agreement " +
          "that applied to you remains identifiable.",
      },
    ],
  },
  {
    id: "law",
    heading: "19. Governing law and disputes",
    blocks: [
      {
        kind: "paragraph",
        text: context.entity.governingLaw
          ? `These Terms are governed by ${context.entity.governingLaw}, and the courts of ` +
            `${context.entity.jurisdiction ?? "the operator's place of establishment"} have ` +
            "jurisdiction over a dispute, without prejudice to the rights a consumer has in their " +
            "own country."
          : "These Terms are governed by the law applicable at the operator's place of " +
            "establishment, without regard to conflict-of-law rules, and a dispute is heard by the " +
            "competent courts there. This does not remove the protection a consumer has under the " +
            "mandatory law of their own country.",
      },
      {
        kind: "paragraph",
        text: [
          "Before starting a dispute, write to us through the ",
          { link: { text: "contact page", href: context.path("contact") } },
          " and give us 30 days to answer. Most problems end there.",
        ],
      },
    ],
  },
  {
    id: "contact",
    heading: "20. Contact",
    blocks: [
      {
        kind: "paragraph",
        text: [
          "Questions about these Terms, a notice about a sanction or a legal request go to the ",
          { link: { text: "contact page", href: context.path("contact") } },
          ". The mailboxes listed there are the only official channels.",
        ],
      },
      ...(context.entity.addressLines.length > 0
        ? [
            {
              kind: "paragraph" as const,
              text: `${context.entity.legalName ?? context.entity.tradingName} — ${context.entity.addressLines.join(", ")}`,
            },
          ]
        : []),
    ],
  },
];
