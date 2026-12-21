import { z } from "zod";

/**
 * Client-side mirrors of the backend validation rules (ADR-13). The backend stays the source of
 * truth; these schemas exist so a user sees the problem before a round trip.
 */
const USERNAME_PATTERN = /^[a-zA-Z0-9_]+$/;
const SPECIAL_CHARACTER = /[!@#$%^&*(),.?":{}|<>_+\-=[\]~`]/;

export const passwordSchema = z
  .string()
  .min(8, "Use at least 8 characters")
  .max(128, "Use at most 128 characters")
  .refine((value) => /[A-Z]/.test(value), "Add an uppercase letter")
  .refine((value) => /[a-z]/.test(value), "Add a lowercase letter")
  .refine((value) => /\d/.test(value), "Add a digit")
  .refine((value) => SPECIAL_CHARACTER.test(value), "Add a special character");

const emailSchema = z
  .string()
  .min(1, "Enter your email address")
  .email("Enter a valid email address");

/**
 * Login accepts either an email address or a username. A username can never contain `@`, so the
 * email format is only enforced when the value looks like an address; the backend stays the
 * source of truth for the actual lookup.
 */
export const loginSchema = z.object({
  identifier: z
    .string()
    .trim()
    .min(1, "Enter your email address or username")
    .max(255, "Use at most 255 characters")
    .refine(
      (value) => !value.includes("@") || emailSchema.safeParse(value).success,
      "Enter a valid email address",
    ),
  password: z.string().min(1, "Enter your password"),
});

export type LoginValues = z.infer<typeof loginSchema>;

export const registerSchema = z.object({
  username: z
    .string()
    .min(3, "Use at least 3 characters")
    .max(50, "Use at most 50 characters")
    .regex(USERNAME_PATTERN, "Use letters, digits and underscores only"),
  email: emailSchema,
  password: passwordSchema,
  display_name: z.string().max(100, "Use at most 100 characters").optional(),
  accept_terms: z.boolean().refine((value) => value, "Accept the terms to continue"),
});

export type RegisterValues = z.infer<typeof registerSchema>;

/** Step 2 of a sign-up: the pending registration id plus the mailed code. */
export const registerCodeSchema = z.object({
  registration_id: z.string().min(1),
  code: z.string().length(6, "Enter the 6-digit code").regex(/^\d+$/, "Use digits only"),
});

export type RegisterCodeValues = z.infer<typeof registerCodeSchema>;

export const forgotPasswordSchema = z.object({
  email: emailSchema,
});

export type ForgotPasswordValues = z.infer<typeof forgotPasswordSchema>;

/** Reset is one step now: the code and the new password arrive together. */
export const resetPasswordSchema = z.object({
  email: emailSchema,
  code: z.string().length(6, "Enter the 6-digit code").regex(/^\d+$/, "Use digits only"),
  new_password: passwordSchema,
});

export type ResetPasswordValues = z.infer<typeof resetPasswordSchema>;

export const passwordChangeSchema = z
  .object({
    current_password: z.string().min(1, "Enter your current password"),
    new_password: passwordSchema,
    confirm_password: z.string().min(1, "Repeat the new password"),
  })
  .refine((values) => values.new_password === values.confirm_password, {
    path: ["confirm_password"],
    message: "The two passwords do not match",
  });

export type PasswordChangeValues = z.infer<typeof passwordChangeSchema>;

export const emailChangeSchema = z.object({
  new_email: emailSchema,
  current_password: z.string().min(1, "Enter your password"),
});

export type EmailChangeValues = z.infer<typeof emailChangeSchema>;

export const emailCodeSchema = z.object({
  code: z.string().length(6, "Enter the 6-digit code").regex(/^\d+$/, "Use digits only"),
});

export type EmailCodeValues = z.infer<typeof emailCodeSchema>;

export const profileSchema = z.object({
  display_name: z.string().max(100, "Use at most 100 characters").optional(),
  biography: z.string().max(2000, "Use at most 2000 characters").optional(),
});

export type ProfileValues = z.infer<typeof profileSchema>;
