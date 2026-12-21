import { z } from "zod";

/** Client mirrors of the social endpoints' validation rules (memory-bank/reference/api.md). */

/** The server's cap (`service::social::create_comment` refuses a longer comment). */
export const COMMENT_MAX_LENGTH = 5000;

export const commentSchema = z.object({
  content: z
    .string()
    .trim()
    .min(1, "Write something first")
    .max(COMMENT_MAX_LENGTH, `Use at most ${COMMENT_MAX_LENGTH} characters`),
});

export type CommentValues = z.infer<typeof commentSchema>;

export const contentReportSchema = z.object({
  policyClause: z
    .string()
    .trim()
    .min(1, "Name the policy clause")
    .max(50, "Use at most 50 characters"),
  reason: z.string().trim().min(1, "Explain the problem").max(5000, "Use at most 5000 characters"),
});

export type ContentReportValues = z.infer<typeof contentReportSchema>;

export const errorReportTypes = ["typo", "formatting", "technical"] as const;

export const errorReportSchema = z.object({
  reportType: z.enum(errorReportTypes),
  description: z
    .string()
    .trim()
    .min(1, "Describe the problem")
    .max(5000, "Use at most 5000 characters"),
});

export type ErrorReportValues = z.infer<typeof errorReportSchema>;

export const copyrightReportSchema = z.object({
  targetType: z.enum(["story", "chapter"]),
  targetId: z.string().trim().regex(/^\d+$/, "Enter a valid id"),
  fullName: z.string().trim().min(1, "Enter your full name").max(255),
  contactEmail: z.string().trim().email("Enter a valid email address").max(255),
  copyrightWork: z.string().trim().min(1, "Describe the original work").max(5000),
  description: z.string().trim().min(1, "Explain the infringement").max(5000),
  goodFaith: z.string().trim().min(1, "Add a good faith statement").max(5000),
  signature: z.string().trim().min(1, "Sign the complaint").max(255),
});

export type CopyrightReportValues = z.infer<typeof copyrightReportSchema>;
