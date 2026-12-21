import type { LegalContext, LegalDocument } from "@/lib/legal/types";

/**
 * Refund and Payment Policy.
 *
 * Modelled on the money code, not on a template: `service/order.rs` credits coins only on a
 * confirmed payment, reverses the ledger on a refund and falls back to a manual transfer when the
 * coins were already spent (`manual_refund_required`); partial and overpaid settlements are flagged
 * for review; AI generation refunds the undelivered part; payout requests wait for an operator.
 */
export const refunds = (context: LegalContext): LegalDocument => [
  {
    id: "scope",
    heading: "1. What this policy covers",
    blocks: [
      {
        kind: "paragraph",
        text:
          "This policy explains what you pay for, when money comes back and when it does not. It " +
          "covers coin purchases, chapter unlocks, tips, subscriptions and AI generation. Author " +
          "payouts are described at the end because they are money leaving the platform, not money " +
          "returned to a reader.",
      },
      {
        kind: "paragraph",
        text: [
          "Buying coins means accepting this policy as well as the ",
          { link: { text: "Terms of Service", href: context.path("terms") } },
          ".",
        ],
      },
    ],
  },
  {
    id: "coins-are-credits",
    heading: "2. Coins are prepaid credits",
    blocks: [
      {
        kind: "paragraph",
        text:
          "A purchase converts money into coins at the rate shown before you pay. Coins are not " +
          "money: they cannot be withdrawn, transferred to another account or spent outside the " +
          "platform, and they carry no cash value. What you buy is the right to use them for the " +
          "features priced in coins.",
      },
      {
        kind: "paragraph",
        text:
          "Because a coin is a credit rather than a product sitting in a warehouse, the question is " +
          'never "can I return the coin" but "has the coin been spent". A spent coin paid for ' +
          "delivered content; an unspent coin buys nothing yet.",
      },
    ],
  },
  {
    id: "crypto",
    heading: "3. Crypto payments are irreversible",
    blocks: [
      {
        kind: "notice",
        tone: "warning",
        title: "Check the amount and the coin before you send",
        text:
          "Payments are made in a cryptocurrency of your choice to a hosted invoice. A blockchain " +
          "transfer cannot be recalled by us or by the payment provider. Once a payment is " +
          "confirmed, the only route back is a manual transfer we initiate, and that depends on the " +
          "case being accepted under this policy — not on a button you can press.",
      },
      {
        kind: "paragraph",
        text:
          "The invoice has a lifetime and an amount. Sending a different coin, a different amount, " +
          "or sending after the invoice expired puts the order into review instead of crediting it " +
          "automatically.",
      },
    ],
  },
  {
    id: "when-we-refund",
    heading: "4. When we refund",
    blocks: [
      {
        kind: "table",
        caption: "Order outcomes and what follows",
        head: ["What happened", "Coins credited", "What you get"],
        rows: [
          [
            "Invoice expired, or the provider reports the payment as failed, and no money was confirmed",
            "None",
            "Nothing to refund; start a new order.",
          ],
          [
            "Money arrived after the invoice expired, or in a different amount than expected",
            "None until it is reviewed",
            "An operator checks what arrived. If it can be applied, the order is credited; if not, the transfer is returned manually.",
          ],
          [
            "Partial payment: less arrived than the invoice asked for",
            "None",
            "The order is flagged for review. Either the shortfall is settled or the money is returned manually — the partial amount never credits a partial order.",
          ],
          [
            "Overpayment: more arrived than the invoice asked for",
            "The ordered amount",
            "You receive what you ordered; the surplus is flagged and returned manually once an operator has reconciled it.",
          ],
          [
            "The same payment is reported twice",
            "Once",
            "Duplicate callbacks are ignored. If you were charged twice, the second charge is reviewed and returned manually.",
          ],
          [
            "You were charged and no coins arrived",
            "None",
            "Contact us with the order reference. Once the provider confirms the payment, we either credit the coins or return the money.",
          ],
        ],
      },
      {
        kind: "paragraph",
        text:
          "A refund is always made against the order it belongs to. Where the coins were already " +
          "credited and are still in your balance, they are taken back when the order is refunded. " +
          "Where you have already spent them, the reversal cannot be a debit, so the order is " +
          "marked as requiring a manual refund and the money is returned by transfer.",
      },
    ],
  },
  {
    id: "when-we-do-not-refund",
    heading: "5. When we do not refund",
    blocks: [
      {
        kind: "list",
        items: [
          "Coins you have spent: an unlocked chapter, a tip to an author, a subscription period that has begun or an AI generation that was delivered.",
          "A change of mind about a story you have read.",
          "An account closed or banned for a breach of the Terms or the Content Rules, including the coin balance left on it.",
          "A dispute about whether a story is to your taste, or about the behaviour of a character in fiction.",
          "Coins bought and left unspent for longer than the withdrawal window described in section 9, where the law allows that limit.",
        ],
      },
      {
        kind: "paragraph",
        text:
          "If you believe a charge was made without your authorisation, tell us before you contact " +
          "your bank or the payment provider: an open dispute usually freezes the order, and we can " +
          "resolve it faster directly.",
      },
    ],
  },
  {
    id: "how-refunds-are-made",
    heading: "6. How a refund is processed",
    blocks: [
      {
        kind: "list",
        ordered: true,
        items: [
          "You contact support with the order reference and what went wrong. The order reference is on the order page and in the confirmation e-mail.",
          "An operator checks the order against what the payment provider reports. Nothing is refunded on the strength of a screenshot alone.",
          'If the order can be refunded, the coins are reversed and the order moves to "refunded". The money itself is transferred back by an operator, because a crypto payment has no reversal call.',
          "The transfer goes to the address or account the money came from. We do not send a refund to a different address.",
          "Network fees already paid are not recoverable and are not included in a refund.",
        ],
      },
      {
        kind: "paragraph",
        text:
          "Expect an answer within five working days. The transfer itself depends on the network " +
          "and on the provider, and the confirmation can take longer than the decision.",
      },
    ],
  },
  {
    id: "ai-generation",
    heading: "7. AI-assisted generation",
    blocks: [
      {
        kind: "paragraph",
        text:
          "An AI generation is charged once, before it starts. The charge covers a number of " +
          "chapters, and the platform refunds what it did not deliver, automatically:",
      },
      {
        kind: "table",
        caption: "AI generation refunds",
        head: ["Situation", "Outcome"],
        rows: [
          ["You cancel a job that has not started", "The full charge is returned to your balance."],
          [
            "The job fails after delivering some chapters",
            "The chapters that were never delivered are returned.",
          ],
          [
            "The job stops short of the requested chapter count",
            "The missing chapters are returned.",
          ],
          ["The job completes", "Nothing to refund; the chapters are yours to edit."],
        ],
      },
      {
        kind: "paragraph",
        text:
          "These refunds land in coins, not in money, because the generation was paid in coins. If " +
          "the coins themselves were bought and you want the money back, sections 5 and 9 apply.",
      },
    ],
  },
  {
    id: "subscriptions",
    heading: "8. Subscriptions",
    blocks: [
      {
        kind: "paragraph",
        text:
          "A plan is paid for with coins and runs for the period the plan states. There is no " +
          "stored payment method and no automatic renewal: when the period ends, the benefits end " +
          "with it unless you buy another period. Buying the next period before the current one " +
          "ends extends it instead of replacing it.",
      },
      {
        kind: "paragraph",
        text:
          "A started period is not refunded pro rata, and cancelling a plan does not return the " +
          "coins that already bought it. If a plan is withdrawn or ended by the platform before it " +
          "runs out, the unused part is returned in coins.",
      },
    ],
  },
  {
    id: "statutory-rights",
    heading: "9. Your statutory rights",
    blocks: [
      {
        kind: "paragraph",
        text:
          "Where the law gives you a right to withdraw from a distance purchase — 14 days in the " +
          "European Union and the United Kingdom — that right applies to coins you have bought and " +
          "not spent. Ask within 14 days of the purchase and we return the money for the unspent " +
          "part, less nothing but the network fee the payment already cost.",
      },
      {
        kind: "paragraph",
        text:
          "Digital content that has been supplied is different. When you spend coins — unlocking a " +
          "chapter, tipping an author, starting a subscription period or running a generation — you " +
          "ask for that content immediately and accept that the withdrawal right ends once it has " +
          'been supplied. This is why the "when we do not refund" list above starts with spent ' +
          "coins.",
      },
      {
        kind: "paragraph",
        text:
          "Nothing in this policy removes a right you have under the consumer law of your country, " +
          "including a right to a remedy where a paid feature did not work at all.",
      },
    ],
  },
  {
    id: "payouts",
    heading: "10. Author payouts",
    blocks: [
      {
        kind: "paragraph",
        text:
          "An author sees the coins their work has earned and can request a payout once the " +
          "balance reaches the minimum shown in the earnings area. A request is a queue entry, not " +
          "a transfer: an operator approves it, marks it paid when the money has left, or rejects " +
          "it with a reason.",
      },
      {
        kind: "list",
        items: [
          "Only one request can be open at a time.",
          "A request that is rejected or fails returns the coins to the earned balance.",
          "The transfer is made outside the platform, in the payment method recorded on the request.",
          "Earnings obtained by moving coins between accounts you control, or by any other fraud, are reversed.",
        ],
      },
    ],
  },
  {
    id: "disputes",
    heading: "11. Chargebacks and suspected fraud",
    blocks: [
      {
        kind: "paragraph",
        text:
          "If a payment is reversed at the provider, the coins it credited are removed from the " +
          "account. An account left with a negative balance cannot buy more coins until it is " +
          "settled, and an account behind a fraudulent dispute may be suspended while the dispute " +
          "is open.",
      },
    ],
  },
  {
    id: "contact",
    heading: "12. Contact",
    blocks: [
      {
        kind: "paragraph",
        text: [
          "Payment questions go to support through the ",
          { link: { text: "contact page", href: context.path("contact") } },
          ". Include the order reference, the amount and the date; that is what makes an answer " +
            "possible on the first reply.",
        ],
      },
    ],
  },
];
