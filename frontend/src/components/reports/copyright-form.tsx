"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm } from "react-hook-form";
import { toast } from "sonner";

import { FieldMessage } from "@/components/forms/field-message";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { SelectField } from "@/components/ui/select-field";
import { Textarea } from "@/components/ui/textarea";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";
import { copyrightReportSchema, type CopyrightReportValues } from "@/lib/schemas/social";

/** Public copyright complaint form (`POST /reports/copyright`). */
export function CopyrightForm({ defaultTargetId }: { defaultTargetId?: number }) {
  const form = useForm<CopyrightReportValues>({
    resolver: zodResolver(copyrightReportSchema),
    defaultValues: {
      targetType: "story",
      targetId: defaultTargetId ? String(defaultTargetId) : "1",
      fullName: "",
      contactEmail: "",
      copyrightWork: "",
      description: "",
      goodFaith: "",
      signature: "",
    },
  });

  const errors = form.formState.errors;

  async function submit(values: CopyrightReportValues) {
    const { error, response } = await browserApi.POST("/api/v1/reports/copyright", {
      body: {
        target_type: values.targetType,
        target_id: Number.parseInt(values.targetId, 10),
        full_name: values.fullName,
        contact_email: values.contactEmail,
        copyright_work: values.copyrightWork,
        description: values.description,
        good_faith_statement: values.goodFaith,
        signature: values.signature,
      },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      return;
    }

    toast.success(t("reports.sent"));
    form.reset();
  }

  return (
    <form onSubmit={form.handleSubmit(submit)} noValidate className="flex flex-col gap-4">
      <div className="grid gap-4 sm:grid-cols-2">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="copyright-target-type">{t("reports.targetType")}</Label>
          <Controller
            control={form.control}
            name="targetType"
            render={({ field }) => (
              <SelectField
                id="copyright-target-type"
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                options={[
                  { value: "story", label: t("reports.targetStory") },
                  { value: "chapter", label: t("reports.targetChapter") },
                ]}
              />
            )}
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="copyright-target-id">{t("reports.targetId")}</Label>
          <Input
            id="copyright-target-id"
            inputMode="numeric"
            aria-invalid={Boolean(errors.targetId)}
            {...form.register("targetId")}
          />
          <FieldMessage message={errors.targetId?.message} />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="copyright-name">{t("reports.fullName")}</Label>
          <Input
            id="copyright-name"
            aria-invalid={Boolean(errors.fullName)}
            {...form.register("fullName")}
          />
          <FieldMessage message={errors.fullName?.message} />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="copyright-email">{t("reports.contactEmail")}</Label>
          <Input
            id="copyright-email"
            type="email"
            aria-invalid={Boolean(errors.contactEmail)}
            {...form.register("contactEmail")}
          />
          <FieldMessage message={errors.contactEmail?.message} />
        </div>
      </div>

      {(
        [
          ["copyrightWork", t("reports.copyrightWork")],
          ["description", t("reports.description")],
          ["goodFaith", t("reports.goodFaith")],
        ] as const
      ).map(([field, label]) => (
        <div key={field} className="flex flex-col gap-1.5">
          <Label htmlFor={`copyright-${field}`}>{label}</Label>
          <Textarea
            id={`copyright-${field}`}
            rows={4}
            aria-invalid={Boolean(errors[field])}
            {...form.register(field)}
          />
          <FieldMessage message={errors[field]?.message} />
        </div>
      ))}

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="copyright-signature">{t("reports.signature")}</Label>
        <Input
          id="copyright-signature"
          aria-invalid={Boolean(errors.signature)}
          {...form.register("signature")}
        />
        <FieldMessage message={errors.signature?.message} />
      </div>

      <Button type="submit" className="w-fit" disabled={form.formState.isSubmitting}>
        {t("reports.copyrightSubmit")}
      </Button>
    </form>
  );
}
