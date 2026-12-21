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
import {
  contentReportSchema,
  errorReportSchema,
  type ContentReportValues,
  type ErrorReportValues,
} from "@/lib/schemas/social";

const ERROR_TYPE_LABELS: Record<string, string> = {
  typo: t("reports.errorTypeTypo"),
  formatting: t("reports.errorTypeFormatting"),
  technical: t("reports.errorTypeTechnical"),
};

/** Policy report against the open chapter. */
export function ContentReportForm({
  chapterId,
  onDone,
}: {
  chapterId: number;
  onDone: () => void;
}) {
  const form = useForm<ContentReportValues>({ resolver: zodResolver(contentReportSchema) });
  const errors = form.formState.errors;

  async function submit(values: ContentReportValues) {
    const { error, response } = await browserApi.POST("/api/v1/reports/content", {
      body: {
        target_type: "chapter",
        target_id: chapterId,
        policy_clause: values.policyClause,
        reason: values.reason,
      },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      return;
    }

    toast.success(t("reports.sent"));
    form.reset();
    onDone();
  }

  return (
    <form onSubmit={form.handleSubmit(submit)} noValidate className="flex flex-col gap-3">
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="report-policy">{t("reports.policyClause")}</Label>
        <Input
          id="report-policy"
          placeholder={t("reports.policyPlaceholder")}
          aria-invalid={Boolean(errors.policyClause)}
          {...form.register("policyClause")}
        />
        <FieldMessage message={errors.policyClause?.message} />
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="report-reason">{t("reports.reason")}</Label>
        <Textarea
          id="report-reason"
          rows={4}
          aria-invalid={Boolean(errors.reason)}
          {...form.register("reason")}
        />
        <FieldMessage message={errors.reason?.message} />
      </div>
      <Button type="submit" className="w-fit" disabled={form.formState.isSubmitting}>
        {t("reports.submit")}
      </Button>
    </form>
  );
}

/** Typo/formatting/technical report against the open chapter. */
export function ErrorReportForm({
  storyId,
  chapterId,
  onDone,
}: {
  storyId: number;
  chapterId: number;
  onDone: () => void;
}) {
  const form = useForm<ErrorReportValues>({
    resolver: zodResolver(errorReportSchema),
    defaultValues: { reportType: "typo", description: "" },
  });
  const errors = form.formState.errors;

  async function submit(values: ErrorReportValues) {
    const { error, response } = await browserApi.POST("/api/v1/reports/error", {
      body: {
        story_id: storyId,
        chapter_id: chapterId,
        report_type: values.reportType,
        description: values.description,
      },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      return;
    }

    toast.success(t("reports.sent"));
    form.reset({ reportType: "typo", description: "" });
    onDone();
  }

  return (
    <form onSubmit={form.handleSubmit(submit)} noValidate className="flex flex-col gap-3">
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="report-type">{t("reports.errorType")}</Label>
        <Controller
          control={form.control}
          name="reportType"
          render={({ field }) => (
            <SelectField
              id="report-type"
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              options={Object.entries(ERROR_TYPE_LABELS).map(([value, label]) => ({
                value,
                label,
              }))}
            />
          )}
        />
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="report-description">{t("reports.description")}</Label>
        <Textarea
          id="report-description"
          rows={4}
          aria-invalid={Boolean(errors.description)}
          {...form.register("description")}
        />
        <FieldMessage message={errors.description?.message} />
      </div>
      <Button type="submit" className="w-fit" disabled={form.formState.isSubmitting}>
        {t("reports.submit")}
      </Button>
    </form>
  );
}
