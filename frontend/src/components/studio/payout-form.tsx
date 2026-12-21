"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRouter } from "next/navigation";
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
import { formatCoins } from "@/lib/format";
import { t } from "@/lib/i18n";
import { payoutMethods, payoutSchema, type PayoutValues } from "@/lib/schemas/studio";

type Props = {
  available: number;
  minimum: number;
  hasPending: boolean;
};

function methodLabel(method: string) {
  if (method === "bank_transfer") return t("studio.methodBank");
  if (method === "paypal") return t("studio.methodPaypal");
  return t("studio.methodOther");
}

/** Payout request: the backend only accepts one pending request, so that case is disabled. */
export function PayoutForm({ available, minimum, hasPending }: Props) {
  const router = useRouter();
  const canRequest = !hasPending && available >= minimum;

  const form = useForm<PayoutValues>({
    resolver: zodResolver(payoutSchema),
    defaultValues: {
      amount: String(Math.max(minimum, 0)),
      paymentMethod: "bank_transfer",
      notes: "",
    },
  });

  const errors = form.formState.errors;

  async function submit(values: PayoutValues) {
    const amount = Number.parseInt(values.amount, 10);

    if (amount < minimum) {
      toast.error(t("studio.payoutMinimum"));
      return;
    }
    if (amount > available) {
      toast.error(t("studio.payoutTooLarge"));
      return;
    }

    const { error, response } = await browserApi.POST("/api/v1/authors/me/payout-request", {
      body: {
        amount,
        payment_method: values.paymentMethod,
        notes: values.notes || null,
      },
    });

    if (response.status === 409) {
      toast.error(t("studio.payoutPending"));
      return;
    }
    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      return;
    }

    toast.success(t("studio.payoutSubmitted"));
    form.reset({ amount: String(minimum), paymentMethod: "bank_transfer", notes: "" });
    router.refresh();
  }

  return (
    <form onSubmit={form.handleSubmit(submit)} noValidate className="flex flex-col gap-3">
      {!canRequest ? (
        <p className="text-sm text-muted-foreground">
          {hasPending
            ? t("studio.payoutPending")
            : `${t("studio.minimumPayoutLabel")}: ${formatCoins(minimum)} · ${t("studio.availableLabel")}: ${formatCoins(available)}`}
        </p>
      ) : null}

      <div className="flex flex-wrap items-end gap-3">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="payout-amount">{t("studio.payoutAmount")}</Label>
          <Input
            id="payout-amount"
            inputMode="numeric"
            className="w-32"
            disabled={!canRequest}
            aria-invalid={Boolean(errors.amount)}
            {...form.register("amount")}
          />
          <FieldMessage message={errors.amount?.message} />
        </div>

        <div className="flex flex-col gap-1.5">
          <Label htmlFor="payout-method">{t("studio.payoutMethod")}</Label>
          <Controller
            control={form.control}
            name="paymentMethod"
            render={({ field }) => (
              <SelectField
                id="payout-method"
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                disabled={!canRequest}
                options={payoutMethods.map((method) => ({
                  value: method,
                  label: methodLabel(method),
                }))}
              />
            )}
          />
        </div>
      </div>

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="payout-notes">{t("studio.payoutNotes")}</Label>
        <Textarea id="payout-notes" rows={3} disabled={!canRequest} {...form.register("notes")} />
        <FieldMessage message={errors.notes?.message} />
      </div>

      <Button type="submit" className="w-fit" disabled={!canRequest || form.formState.isSubmitting}>
        {t("studio.payoutSubmit")}
      </Button>
    </form>
  );
}
