import { z } from "zod";

/** Client mirrors of the story/chapter/payout rules in `memory-bank/reference/api.md`. */

export const storySchema = z.object({
  title: z.string().trim().min(1, "Enter a title").max(255, "Use at most 255 characters"),
  description: z.string().trim().max(5000, "Use at most 5000 characters"),
  categoryIds: z.array(z.number().int().positive()).max(3, "Choose at most 3 categories"),
});

export type StoryValues = z.infer<typeof storySchema>;

export const chapterSchema = z
  .object({
    title: z.string().trim().min(1, "Enter a chapter title").max(255, "Use at most 255 characters"),
    content: z.string().min(1, "Write the chapter text"),
    contentWarning: z.string().trim().max(255, "Use at most 255 characters"),
    ordering: z.string().regex(/^\d*$/, "Use a whole number"),
    isFree: z.boolean(),
    priceCoins: z.string().regex(/^\d*$/, "Use a whole number"),
  })
  // A paid chapter with no price would hand out the text for free in the reader.
  .superRefine((values, context) => {
    if (!values.isFree && parseOptionalNumber(values.priceCoins) <= 0) {
      context.addIssue({
        code: "custom",
        path: ["priceCoins"],
        message: "A paid chapter needs a price of at least 1 coin",
      });
    }
  });

export type ChapterValues = z.infer<typeof chapterSchema>;

export const payoutMethods = ["bank_transfer", "paypal", "other"] as const;

export const payoutSchema = z.object({
  amount: z.string().regex(/^\d+$/, "Enter a whole number of coins"),
  paymentMethod: z.enum(payoutMethods),
  notes: z.string().trim().max(500, "Use at most 500 characters"),
});

export type PayoutValues = z.infer<typeof payoutSchema>;

/** `""` → `null`, `"12"` → `12`; anything else is treated as "not chosen". */
export function parseOptionalId(raw: string): number | null {
  const value = Number.parseInt(raw, 10);
  return Number.isFinite(value) && value > 0 ? value : null;
}

/** Same for counts and prices, defaulting to `0` (the backend's "append"/"free" value). */
export function parseOptionalNumber(raw: string): number {
  const value = Number.parseInt(raw, 10);
  return Number.isFinite(value) && value > 0 ? value : 0;
}
