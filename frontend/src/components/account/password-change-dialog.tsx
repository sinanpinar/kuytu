"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";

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
import { Label } from "@/components/ui/label";
import { useCountdown } from "@/hooks/use-countdown";
import { SESSION_QUERY_KEY } from "@/hooks/use-session";
import { changePassword, type AuthFailure } from "@/lib/auth/client";
import { passwordChangeSchema, type PasswordChangeValues } from "@/lib/auth/schemas";
import { bindServerFieldError } from "@/lib/form-errors";
import { t } from "@/lib/i18n";

const PASSWORD_FIELDS = [
  "current_password",
  "new_password",
  "confirm_password",
] as const satisfies readonly (keyof PasswordChangeValues)[];

/**
 * Change the password from the account page.
 *
 * The backend revokes every other session and returns a rotated pair, which the BFF writes into
 * fresh cookies — so this device stays signed in while every other one is thrown out.
 */
export function PasswordChangeDialog() {
  const queryClient = useQueryClient();
  const countdown = useCountdown();
  const [open, setOpen] = useState(false);
  const [failure, setFailure] = useState<AuthFailure | null>(null);

  const form = useForm<PasswordChangeValues>({
    resolver: zodResolver(passwordChangeSchema),
    defaultValues: { current_password: "", new_password: "", confirm_password: "" },
  });

  async function onSubmit(values: PasswordChangeValues) {
    setFailure(null);
    const result = await changePassword({
      current_password: values.current_password,
      new_password: values.new_password,
    });

    if (!result.ok) {
      countdown.start(result.retryAfter);
      if (!bindServerFieldError(form.setError, result.field, result.message, PASSWORD_FIELDS)) {
        setFailure(result);
      }
      return;
    }

    await queryClient.invalidateQueries({ queryKey: SESSION_QUERY_KEY });
    form.reset();
    setOpen(false);
    toast.success(t("account.changePasswordDone"));
  }

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger
        render={
          <Button variant="outline" size="sm">
            {t("account.changePassword")}
          </Button>
        }
      />
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t("account.changePasswordTitle")}</DialogTitle>
          <DialogDescription>{t("account.changePasswordDescription")}</DialogDescription>
        </DialogHeader>

        <form
          onSubmit={form.handleSubmit(onSubmit)}
          noValidate
          className="flex flex-col gap-(--density-stack)"
        >
          <FormFailure failure={failure} countdown={countdown} />

          <div className="flex flex-col gap-1.5">
            <Label htmlFor="current-password">{t("account.currentPassword")}</Label>
            <PasswordInput
              id="current-password"
              autoComplete="current-password"
              aria-invalid={Boolean(form.formState.errors.current_password)}
              {...form.register("current_password")}
            />
            <FieldMessage message={form.formState.errors.current_password?.message} />
          </div>

          <div className="flex flex-col gap-1.5">
            <Label htmlFor="new-password">{t("auth.newPassword")}</Label>
            <PasswordInput
              id="new-password"
              autoComplete="new-password"
              aria-invalid={Boolean(form.formState.errors.new_password)}
              {...form.register("new_password")}
            />
            <FieldMessage message={form.formState.errors.new_password?.message} />
          </div>

          <div className="flex flex-col gap-1.5">
            <Label htmlFor="confirm-password">{t("account.confirmPassword")}</Label>
            <PasswordInput
              id="confirm-password"
              autoComplete="new-password"
              aria-invalid={Boolean(form.formState.errors.confirm_password)}
              {...form.register("confirm_password")}
            />
            <FieldMessage message={form.formState.errors.confirm_password?.message} />
          </div>

          <div className="flex flex-wrap justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
              {t("account.cancel")}
            </Button>
            <Button type="submit" disabled={form.formState.isSubmitting || countdown.active}>
              {form.formState.isSubmitting
                ? t("auth.submitting")
                : t("account.changePasswordSubmit")}
            </Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  );
}
