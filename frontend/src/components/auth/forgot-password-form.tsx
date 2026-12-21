"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { AuthSwitchLink } from "@/components/auth/auth-switch-link";
import { CodeStep } from "@/components/forms/code-step";
import { FieldMessage } from "@/components/forms/field-message";
import { FormFailure } from "@/components/forms/form-failure";
import { PasswordInput } from "@/components/forms/password-input";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useCountdown } from "@/hooks/use-countdown";
import {
  requestPasswordResetCode,
  resetPasswordWithCode,
  type AuthFailure,
} from "@/lib/auth/client";
import {
  forgotPasswordSchema,
  resetPasswordSchema,
  type ForgotPasswordValues,
  type ResetPasswordValues,
} from "@/lib/auth/schemas";
import { bindServerFieldError } from "@/lib/form-errors";
import { t } from "@/lib/i18n";

const RESET_FIELDS = [
  "email",
  "code",
  "new_password",
] as const satisfies readonly (keyof ResetPasswordValues)[];

type Props = { next?: string };

/** Shared look of the cross-screen link in the success state. */
const switchLink = "text-primary underline underline-offset-4";

/**
 * Password reset in two steps, both with a code (ADR-021).
 *
 * Step 1 asks for the address and mails a 6-digit code. Step 2 takes the code and the new
 * password together - there is no reset link, so nothing in a mailbox can be spent by a scanner
 * and the flow ends with the password already chosen.
 *
 * The backend answers the first step identically for an unknown address, so the UI never reveals
 * whether an account exists.
 */
export function ForgotPasswordForm({ next }: Props = {}) {
  const countdown = useCountdown();
  const [failure, setFailure] = useState<AuthFailure | null>(null);
  const [stage, setStage] = useState<"request" | "reset" | "done">("request");
  const [sentTo, setSentTo] = useState("");
  const [code, setCode] = useState("");
  const [pending, setPending] = useState(false);
  const [resent, setResent] = useState(false);
  const [devCode, setDevCode] = useState<string | null>(null);

  const requestForm = useForm<ForgotPasswordValues>({
    resolver: zodResolver(forgotPasswordSchema),
    defaultValues: { email: "" },
  });

  const resetForm = useForm<ResetPasswordValues>({
    resolver: zodResolver(resetPasswordSchema),
    defaultValues: { email: "", code: "", new_password: "" },
  });

  async function onSubmitEmail(values: ForgotPasswordValues) {
    setFailure(null);
    const result = await requestPasswordResetCode(values.email);

    if (!result.ok) {
      countdown.start(result.retryAfter);
      setFailure(result);
      return;
    }

    setSentTo(values.email);
    setDevCode(result.data.verification_code ?? null);
    resetForm.setValue("email", values.email);
    setResent(false);
    setStage("reset");
  }

  async function onResend() {
    setFailure(null);
    const result = await requestPasswordResetCode(sentTo || resetForm.getValues("email"));
    if (!result.ok) {
      countdown.start(result.retryAfter);
      setFailure(result);
      return;
    }
    setDevCode(result.data.verification_code ?? null);
    setResent(true);
  }

  async function onSubmitReset(values: ResetPasswordValues) {
    setFailure(null);
    setPending(true);
    setCode(values.code);
    const result = await resetPasswordWithCode(values);
    setPending(false);

    if (!result.ok) {
      countdown.start(result.retryAfter);
      if (!bindServerFieldError(resetForm.setError, result.field, result.message, RESET_FIELDS)) {
        setFailure(result);
      }
      return;
    }

    setStage("done");
  }

  if (stage === "done") {
    return (
      <Alert>
        <AlertTitle>{t("auth.resetDone")}</AlertTitle>
        <AlertDescription>
          <AuthSwitchLink screen="login" next={next} className={switchLink}>
            {t("auth.signIn")}
          </AuthSwitchLink>
        </AlertDescription>
      </Alert>
    );
  }

  if (stage === "reset") {
    return (
      <form
        onSubmit={resetForm.handleSubmit(onSubmitReset)}
        noValidate
        className="flex flex-col gap-(--density-stack)"
      >
        <p className="text-sm text-muted-foreground">{t("auth.resetCodeDescription")}</p>

        <CodeStep
          email={sentTo || resetForm.getValues("email")}
          value={code}
          onChange={(value) => {
            setCode(value);
            resetForm.setValue("code", value);
          }}
          onComplete={(value) => {
            resetForm.setValue("code", value);
            void resetForm.handleSubmit(onSubmitReset)();
          }}
          onResend={() => void onResend()}
          pending={pending}
          failure={failure}
          resent={resent}
          hintId="reset-code-hint"
          devCode={devCode}
        />

        <div className="flex flex-col gap-1.5">
          <Label htmlFor="reset-new-password">{t("auth.newPassword")}</Label>
          <PasswordInput
            id="reset-new-password"
            autoComplete="new-password"
            aria-invalid={Boolean(resetForm.formState.errors.new_password)}
            {...resetForm.register("new_password")}
          />
          <FieldMessage message={resetForm.formState.errors.new_password?.message} />
        </div>

        <Button type="submit" disabled={pending || countdown.active || code.length < 6}>
          {pending ? t("auth.codeChecking") : t("auth.submitReset")}
        </Button>
      </form>
    );
  }

  return (
    <form
      onSubmit={requestForm.handleSubmit(onSubmitEmail)}
      noValidate
      className="flex flex-col gap-(--density-stack)"
    >
      <FormFailure failure={failure} countdown={countdown} />

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="forgot-email">{t("auth.email")}</Label>
        <Input
          id="forgot-email"
          type="email"
          autoComplete="email"
          aria-invalid={Boolean(requestForm.formState.errors.email)}
          {...requestForm.register("email")}
        />
        <FieldMessage message={requestForm.formState.errors.email?.message} />
      </div>

      <Button type="submit" disabled={requestForm.formState.isSubmitting || countdown.active}>
        {requestForm.formState.isSubmitting ? t("auth.submitting") : t("auth.submitForgot")}
      </Button>
    </form>
  );
}
