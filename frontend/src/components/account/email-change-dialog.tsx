"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";

import { CodeStep } from "@/components/forms/code-step";
import { FieldMessage } from "@/components/forms/field-message";
import { FormFailure } from "@/components/forms/form-failure";
import { PasswordInput } from "@/components/forms/password-input";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useCountdown } from "@/hooks/use-countdown";
import { confirmEmailChange, requestEmailChange, type AuthFailure } from "@/lib/auth/client";
import { emailChangeSchema, type EmailChangeValues } from "@/lib/auth/schemas";
import { bindServerFieldError } from "@/lib/form-errors";
import { t } from "@/lib/i18n";

const EMAIL_FIELDS = [
  "new_email",
  "current_password",
] as const satisfies readonly (keyof EmailChangeValues)[];

type Stage = "form" | "code";

/**
 * Change the account address from the account page.
 *
 * Two steps, and the second one is mandatory: the code goes to the **new** address and the
 * account keeps the old one until it arrives, so a typo can never lock somebody out of their own
 * account. The current password is required because the address is the recovery channel.
 */
export function EmailChangeDialog() {
  const router = useRouter();
  const countdown = useCountdown();
  const [open, setOpen] = useState(false);
  const [stage, setStage] = useState<Stage>("form");
  const [target, setTarget] = useState("");
  const [code, setCode] = useState("");
  const [pending, setPending] = useState(false);
  const [resent, setResent] = useState(false);
  const [devCode, setDevCode] = useState<string | null>(null);
  const [failure, setFailure] = useState<AuthFailure | null>(null);

  const form = useForm<EmailChangeValues>({
    resolver: zodResolver(emailChangeSchema),
    defaultValues: { new_email: "", current_password: "" },
  });

  function reset() {
    form.reset();
    setStage("form");
    setTarget("");
    setCode("");
    setFailure(null);
    setResent(false);
  }

  async function onSubmit(values: EmailChangeValues) {
    setFailure(null);
    const result = await requestEmailChange(values);

    if (!result.ok) {
      countdown.start(result.retryAfter);
      if (!bindServerFieldError(form.setError, result.field, result.message, EMAIL_FIELDS)) {
        setFailure(result);
      }
      return;
    }

    setTarget(values.new_email);
    setDevCode(result.data.verification_code ?? null);
    setResent(false);
    setStage("code");
  }

  async function confirm(value: string) {
    setPending(true);
    setFailure(null);
    const result = await confirmEmailChange(value);
    setPending(false);

    if (!result.ok) {
      setFailure(result);
      return;
    }

    setOpen(false);
    reset();
    toast.success(t("account.changeEmailDone"));
    // The header menu and the profile card render the old address until the shell re-renders.
    router.refresh();
  }

  async function resend() {
    setFailure(null);
    const result = await requestEmailChange({
      new_email: target,
      current_password: form.getValues("current_password"),
    });
    if (!result.ok) {
      setFailure(result);
      return;
    }
    setCode("");
    setDevCode(result.data.verification_code ?? null);
    setResent(true);
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) reset();
      }}
    >
      <DialogTrigger
        render={
          <Button variant="outline" size="sm">
            {t("account.changeEmail")}
          </Button>
        }
      />
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t("account.changeEmailTitle")}</DialogTitle>
          <DialogDescription>{t("account.changeEmailDescription")}</DialogDescription>
        </DialogHeader>

        {stage === "code" ? (
          <div className="flex flex-col gap-(--density-stack)">
            <CodeStep
              email={target}
              value={code}
              onChange={setCode}
              onComplete={(value) => void confirm(value)}
              onResend={() => void resend()}
              pending={pending}
              failure={failure}
              resent={resent}
              hintId="email-change-hint"
              devCode={devCode}
            />
            <div className="flex flex-wrap justify-end gap-2">
              <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
                {t("account.cancel")}
              </Button>
              <Button
                type="button"
                onClick={() => void confirm(code)}
                disabled={pending || code.length < 6}
              >
                {pending ? t("auth.codeChecking") : t("auth.codeSubmit")}
              </Button>
            </div>
          </div>
        ) : (
          <form
            onSubmit={form.handleSubmit(onSubmit)}
            noValidate
            className="flex flex-col gap-(--density-stack)"
          >
            <FormFailure failure={failure} countdown={countdown} />

            <div className="flex flex-col gap-1.5">
              <Label htmlFor="new-email">{t("account.newEmail")}</Label>
              <Input
                id="new-email"
                type="email"
                autoComplete="email"
                aria-invalid={Boolean(form.formState.errors.new_email)}
                {...form.register("new_email")}
              />
              <FieldMessage message={form.formState.errors.new_email?.message} />
            </div>

            <div className="flex flex-col gap-1.5">
              <Label htmlFor="email-change-password">{t("account.currentPassword")}</Label>
              <PasswordInput
                id="email-change-password"
                autoComplete="current-password"
                aria-invalid={Boolean(form.formState.errors.current_password)}
                {...form.register("current_password")}
              />
              <FieldMessage message={form.formState.errors.current_password?.message} />
            </div>

            <div className="flex flex-wrap justify-end gap-2">
              <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
                {t("account.cancel")}
              </Button>
              <Button type="submit" disabled={form.formState.isSubmitting || countdown.active}>
                {form.formState.isSubmitting
                  ? t("auth.submitting")
                  : t("account.changeEmailSubmit")}
              </Button>
            </div>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}
