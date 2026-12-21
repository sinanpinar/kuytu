"use client";

import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";

/**
 * Send a coin tip to an author (`POST /authors/{author_id}/tip`).
 *
 * Every submit carries a fresh idempotency key, so a double click or a retried request can never
 * move the balance twice. The backend enforces the min/max and the self-tip refusal; this form
 * only mirrors the limits in the field so a reader rarely sees the error.
 */
export function TipForm({
  authorId,
  balance,
  minimum,
  maximum,
}: {
  authorId: number;
  balance: number;
  minimum: number;
  maximum: number;
}) {
  const [amount, setAmount] = useState(String(Math.max(minimum, 1)));
  const [message, setMessage] = useState("");
  const [pending, setPending] = useState(false);

  const parsed = Number.parseInt(amount, 10);
  const valid =
    Number.isFinite(parsed) && parsed >= minimum && parsed <= maximum && parsed <= balance;

  async function submit() {
    if (!valid) return;
    setPending(true);
    const { error, response } = await browserApi.POST("/api/v1/authors/{author_id}/tip", {
      params: { path: { author_id: authorId } },
      body: {
        amount: parsed,
        message: message.trim() ? message.trim() : null,
        idempotency_key: crypto.randomUUID(),
      },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("authorPage.tipDone"));
    setMessage("");
    setPending(false);
  }

  return (
    <div className="flex flex-col gap-(--density-stack)">
      <p className="text-sm text-muted-foreground">{t("authorPage.tipDescription")}</p>
      <p className="text-xs text-muted-foreground">
        {t("authorPage.tipBalance").replace("{coins}", String(balance))}
      </p>

      <div className="flex flex-wrap items-end gap-2">
        <label className="flex w-32 flex-col gap-1 text-xs text-muted-foreground">
          {t("authorPage.tipAmount")}
          <Input
            type="number"
            inputMode="numeric"
            min={minimum}
            max={Math.min(maximum, balance)}
            value={amount}
            onChange={(event) => setAmount(event.target.value)}
          />
        </label>
        <label className="flex min-w-56 flex-1 flex-col gap-1 text-xs text-muted-foreground">
          {t("authorPage.tipMessage")}
          <Input
            value={message}
            maxLength={500}
            onChange={(event) => setMessage(event.target.value)}
          />
        </label>
        <Button size="sm" disabled={!valid || pending} onClick={() => void submit()}>
          {pending ? t("authorPage.tipSending") : t("authorPage.tipSubmit")}
        </Button>
      </div>
    </div>
  );
}

/** Sign-in prompt shown in place of the form for an anonymous visitor. */
export function TipSignInPrompt({ loginHref }: { loginHref: string }) {
  return (
    <p className="text-sm text-muted-foreground">
      <a href={loginHref} className="text-primary underline underline-offset-4">
        {t("authorPage.tipSignIn")}
      </a>
    </p>
  );
}
