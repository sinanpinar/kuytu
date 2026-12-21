"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import Link from "next/link";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Controller, useForm } from "react-hook-form";

import { AuthSwitchLink } from "@/components/auth/auth-switch-link";
import { CodeStep } from "@/components/forms/code-step";
import { FieldMessage } from "@/components/forms/field-message";
import { FormFailure } from "@/components/forms/form-failure";
import { PasswordInput } from "@/components/forms/password-input";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useCountdown } from "@/hooks/use-countdown";
import { SESSION_QUERY_KEY } from "@/hooks/use-session";
import {
  confirmRegistration,
  resendRegistrationCode,
  startRegistration,
  type AuthFailure,
} from "@/lib/auth/client";
import { safeNextPath } from "@/lib/auth/redirect";
import { registerSchema, type RegisterValues } from "@/lib/auth/schemas";
import { bindServerFieldError } from "@/lib/form-errors";
import { t } from "@/lib/i18n";

type Props = { next?: string };

/** Every path the form renders; a server error may only be bound to one of these. */
const REGISTER_FIELDS = [
  "username",
  "email",
  "password",
  "display_name",
  "accept_terms",
] as const satisfies readonly (keyof RegisterValues)[];

/** A conflict always names one taken field; the explanation stays a form-level message. */
const CONFLICT_FIELD: Record<string, keyof RegisterValues> = {
  EMAIL_TAKEN: "email",
  USERNAME_TAKEN: "username",
};

type PendingSignUp = { registrationId: string; email: string; devCode: string | null };

/** Shared look of the cross-screen link under the submit button. */
const switchLink = "text-primary underline underline-offset-4";

/**
 * Registration in two steps (ADR-020).
 *
 * Step 1 collects the fields and mails a code; nothing exists on the server yet. Step 2 asks for
 * the code, and only then is the account created — which is why an abandoned sign-up never holds
 * an address or a username.
 */
export function RegisterForm({ next }: Props) {
  const queryClient = useQueryClient();
  const countdown = useCountdown();
  const [failure, setFailure] = useState<AuthFailure | null>(null);
  const [pendingSignUp, setPendingSignUp] = useState<PendingSignUp | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [resent, setResent] = useState(false);
  const [code, setCode] = useState("");

  const form = useForm<RegisterValues>({
    resolver: zodResolver(registerSchema),
    defaultValues: {
      username: "",
      email: "",
      password: "",
      display_name: "",
      accept_terms: false,
    },
  });

  const errors = form.formState.errors;

  async function onSubmit(values: RegisterValues) {
    setFailure(null);
    const result = await startRegistration(values);

    if (!result.ok) {
      countdown.start(result.retryAfter);

      // "This email is taken" is a longer explanation than an inline hint: focus the field but
      // keep the sentence in the form-level alert, which is also what the reader needs (sign
      // in instead, or use another address).
      const conflictField = CONFLICT_FIELD[result.code];
      if (conflictField) {
        form.setFocus(conflictField);
        setFailure(result);
        return;
      }

      // A plain validation error names its input: show the copy inline instead of above the form.
      if (!bindServerFieldError(form.setError, result.field, result.message, REGISTER_FIELDS)) {
        setFailure(result);
      }
      return;
    }

    setResent(false);
    setPendingSignUp({
      registrationId: result.data.registration_id,
      email: result.data.email,
      // Present only outside production; production mails the code and never echoes it.
      devCode: result.data.verification_code ?? null,
    });
  }

  async function submitCode(code: string) {
    if (!pendingSignUp) return;
    setConfirming(true);
    setFailure(null);
    setResent(false);

    const result = await confirmRegistration({
      registration_id: pendingSignUp.registrationId,
      code,
    });
    setConfirming(false);

    if (!result.ok) {
      setFailure(result);
      return;
    }

    await queryClient.invalidateQueries({ queryKey: SESSION_QUERY_KEY });
    // A hard navigation, not router.push: the earlier redirect to /login is still in the client
    // router cache, so a soft navigation can resolve back to that page. A full load also drops
    // every RSC payload that was fetched before the session existed.
    window.location.assign(safeNextPath(next));
  }

  async function resendCode() {
    if (!pendingSignUp) return;
    setFailure(null);
    const result = await resendRegistrationCode(pendingSignUp.registrationId);
    if (!result.ok) {
      setFailure(result);
      return;
    }
    setResent(true);
  }

  if (pendingSignUp) {
    return (
      <div className="flex flex-col gap-(--density-stack)">
        <p className="text-sm text-muted-foreground">{t("auth.registerCodeDescription")}</p>
        <CodeStep
          email={pendingSignUp.email}
          value={code}
          onChange={setCode}
          onComplete={(value) => void submitCode(value)}
          onResend={() => void resendCode()}
          pending={confirming}
          failure={failure}
          resent={resent}
          devCode={pendingSignUp.devCode}
        />
        <Button
          type="button"
          onClick={() => void submitCode(code)}
          disabled={confirming || code.length < 6}
        >
          {confirming ? t("auth.codeChecking") : t("auth.submitRegisterCode")}
        </Button>
      </div>
    );
  }

  return (
    <form
      onSubmit={form.handleSubmit(onSubmit)}
      noValidate
      className="flex flex-col gap-(--density-stack)"
    >
      <FormFailure failure={failure} countdown={countdown} />

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="register-username">{t("auth.username")}</Label>
        <Input
          id="register-username"
          autoComplete="username"
          aria-invalid={Boolean(errors.username)}
          {...form.register("username")}
        />
        <FieldMessage message={errors.username?.message} />
      </div>

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="register-email">{t("auth.email")}</Label>
        <Input
          id="register-email"
          type="email"
          autoComplete="email"
          aria-invalid={Boolean(errors.email)}
          {...form.register("email")}
        />
        <FieldMessage message={errors.email?.message} />
      </div>

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="register-password">{t("auth.password")}</Label>
        <PasswordInput
          id="register-password"
          autoComplete="new-password"
          aria-invalid={Boolean(errors.password)}
          {...form.register("password")}
        />
        <FieldMessage message={errors.password?.message} />
      </div>

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="register-display-name">{t("auth.displayName")}</Label>
        <Input
          id="register-display-name"
          autoComplete="nickname"
          aria-invalid={Boolean(errors.display_name)}
          {...form.register("display_name")}
        />
        <FieldMessage message={errors.display_name?.message} />
      </div>

      <Controller
        control={form.control}
        name="accept_terms"
        render={({ field }) => (
          <div className="flex flex-col gap-1.5">
            <div className="flex items-start gap-2">
              <Checkbox
                aria-labelledby="register-terms-label"
                checked={field.value === true}
                onCheckedChange={(checked) => field.onChange(checked === true)}
                aria-invalid={Boolean(errors.accept_terms)}
              />
              <div className="flex flex-col gap-1">
                {/* The label text is the checkbox's accessible name, so the links stay outside
                    it: a reader with a screen reader hears the sentence, not a menu. */}
                <Label id="register-terms-label" className="text-sm leading-snug font-normal">
                  {t("auth.acceptTerms")}
                </Label>
                <p className="text-xs text-muted-foreground">
                  <Link
                    href="/terms"
                    className="text-primary underline underline-offset-4 hover:text-primary/80"
                  >
                    {t("legal.pages.terms.label")}
                  </Link>
                  {" · "}
                  <Link
                    href="/privacy"
                    className="text-primary underline underline-offset-4 hover:text-primary/80"
                  >
                    {t("legal.pages.privacy.label")}
                  </Link>
                  {" · "}
                  <Link
                    href="/content-rules"
                    className="text-primary underline underline-offset-4 hover:text-primary/80"
                  >
                    {t("legal.pages.contentRules.label")}
                  </Link>
                </p>
              </div>
            </div>
            <FieldMessage message={errors.accept_terms?.message} />
          </div>
        )}
      />

      <Button type="submit" disabled={form.formState.isSubmitting || countdown.active}>
        {form.formState.isSubmitting ? t("auth.submitting") : t("auth.submitRegister")}
      </Button>

      <p className="text-sm text-muted-foreground">
        {t("auth.haveAccount")}{" "}
        <AuthSwitchLink screen="login" next={next} className={switchLink}>
          {t("auth.signIn")}
        </AuthSwitchLink>
      </p>
    </form>
  );
}
