"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { AuthSwitchLink } from "@/components/auth/auth-switch-link";
import { FieldMessage } from "@/components/forms/field-message";
import { FormFailure } from "@/components/forms/form-failure";
import { PasswordInput } from "@/components/forms/password-input";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useCountdown } from "@/hooks/use-countdown";
import { SESSION_QUERY_KEY } from "@/hooks/use-session";
import { loginWithPassword, type AuthFailure } from "@/lib/auth/client";
import { safeNextPath } from "@/lib/auth/redirect";
import { loginSchema, type LoginValues } from "@/lib/auth/schemas";
import { bindServerFieldError } from "@/lib/form-errors";
import { t } from "@/lib/i18n";

/** The backend answers `identifier`/`password`; bind one of those, never anything else. */
const LOGIN_FIELDS = ["identifier", "password"] as const satisfies readonly (keyof LoginValues)[];

/** Shared look of the two cross-screen links under the submit button. */
const switchLink = "text-primary underline underline-offset-4";

type Props = { next?: string };

/**
 * Login form. Rate limits surface as a countdown from `Retry-After` (never a burst of toasts),
 * and `?next=` is sanitised before navigation so the form cannot become an open redirect.
 */
export function LoginForm({ next }: Props) {
  const queryClient = useQueryClient();
  const countdown = useCountdown();
  const [failure, setFailure] = useState<AuthFailure | null>(null);

  const form = useForm<LoginValues>({
    resolver: zodResolver(loginSchema),
    defaultValues: { identifier: "", password: "" },
  });

  async function onSubmit(values: LoginValues) {
    setFailure(null);
    const result = await loginWithPassword(values);

    if (!result.ok) {
      countdown.start(result.retryAfter);
      // A failed credential check is a 401; show the login copy rather than "session ended".
      const failure: AuthFailure =
        result.code === "UNAUTHORIZED" ? { ...result, message: t("auth.loginFailed") } : result;
      // A validation error names its input; the credential copy is form-level only.
      if (!bindServerFieldError(form.setError, failure.field, failure.message, LOGIN_FIELDS)) {
        setFailure(failure);
      }
      return;
    }

    await queryClient.invalidateQueries({ queryKey: SESSION_QUERY_KEY });
    // A hard navigation, not router.push: the earlier redirect to /login is still in the
    // client router cache, so a soft navigation can resolve back to this page. A full load
    // also drops every RSC payload that was fetched before the session existed.
    window.location.assign(safeNextPath(next));
  }

  return (
    <form
      onSubmit={form.handleSubmit(onSubmit)}
      noValidate
      className="flex flex-col gap-(--density-stack)"
    >
      <FormFailure failure={failure} countdown={countdown} />

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="login-identifier">{t("auth.emailOrUsername")}</Label>
        <Input
          id="login-identifier"
          type="text"
          autoComplete="username"
          autoCapitalize="none"
          spellCheck={false}
          aria-invalid={Boolean(form.formState.errors.identifier)}
          {...form.register("identifier")}
        />
        <FieldMessage message={form.formState.errors.identifier?.message} />
      </div>

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="login-password">{t("auth.password")}</Label>
        <PasswordInput
          id="login-password"
          autoComplete="current-password"
          aria-invalid={Boolean(form.formState.errors.password)}
          {...form.register("password")}
        />
        <FieldMessage message={form.formState.errors.password?.message} />
      </div>

      <Button type="submit" disabled={form.formState.isSubmitting || countdown.active}>
        {form.formState.isSubmitting ? t("auth.submitting") : t("auth.submitLogin")}
      </Button>

      <div className="flex flex-wrap justify-between gap-2 text-sm text-muted-foreground">
        <AuthSwitchLink screen="forgot-password" next={next} className={switchLink}>
          {t("auth.forgotLink")}
        </AuthSwitchLink>
        <span>
          {t("auth.noAccount")}{" "}
          <AuthSwitchLink screen="register" next={next} className={switchLink}>
            {t("auth.createAccount")}
          </AuthSwitchLink>
        </span>
      </div>
    </form>
  );
}
