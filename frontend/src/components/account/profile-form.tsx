"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";

import { FieldMessage } from "@/components/forms/field-message";
import { FormFailure } from "@/components/forms/form-failure";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { SESSION_QUERY_KEY } from "@/hooks/use-session";
import { updateProfile, type AuthFailure } from "@/lib/auth/client";
import { profileSchema, type ProfileValues } from "@/lib/auth/schemas";
import { bindServerFieldError } from "@/lib/form-errors";
import { t } from "@/lib/i18n";

/** Both fields are rendered; a server message may only land on one of them. */
const PROFILE_FIELDS = [
  "display_name",
  "biography",
] as const satisfies readonly (keyof ProfileValues)[];

type Props = {
  displayName: string | null;
  biography: string | null;
};

/**
 * Profile editor for the two fields the backend allows (`PATCH /users/me`). E-mail, password,
 * the data export and account deletion live in their own dialogs on the account settings page
 * (ADR-021, ADR-030), so this form stays on the profile fields alone.
 */
export function ProfileForm({ displayName, biography }: Props) {
  const queryClient = useQueryClient();
  const [failure, setFailure] = useState<AuthFailure | null>(null);

  const initial = { display_name: displayName ?? "", biography: biography ?? "" };
  const form = useForm<ProfileValues>({
    resolver: zodResolver(profileSchema),
    defaultValues: initial,
    // Props are the source of truth: after a refresh (or a save) the fields follow the server
    // value instead of holding the value they were mounted with.
    values: initial,
  });

  const errors = form.formState.errors;

  async function onSubmit(values: ProfileValues) {
    setFailure(null);
    const result = await updateProfile({
      display_name: values.display_name?.trim() ? values.display_name.trim() : null,
      biography: values.biography?.trim() ? values.biography.trim() : null,
    } as ProfileValues);

    if (!result.ok) {
      if (!bindServerFieldError(form.setError, result.field, result.message, PROFILE_FIELDS)) {
        setFailure(result);
      }
      return;
    }

    await queryClient.invalidateQueries({ queryKey: SESSION_QUERY_KEY });
    toast.success(t("account.saved"));
  }

  return (
    <form
      onSubmit={form.handleSubmit(onSubmit)}
      noValidate
      className="flex flex-col gap-(--density-stack)"
    >
      <FormFailure failure={failure} />

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="profile-display-name">{t("account.displayName")}</Label>
        <Input
          id="profile-display-name"
          autoComplete="nickname"
          aria-invalid={Boolean(errors.display_name)}
          {...form.register("display_name")}
        />
        <FieldMessage message={errors.display_name?.message} />
      </div>

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="profile-biography">{t("account.biography")}</Label>
        <Textarea
          id="profile-biography"
          rows={5}
          aria-invalid={Boolean(errors.biography)}
          {...form.register("biography")}
        />
        <FieldMessage message={errors.biography?.message} />
      </div>

      <Button type="submit" className="w-fit" disabled={form.formState.isSubmitting}>
        {form.formState.isSubmitting ? t("account.saving") : t("account.save")}
      </Button>
    </form>
  );
}
