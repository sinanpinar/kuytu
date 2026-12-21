"use client";

import { useEffect } from "react";

import { CodeInput } from "@/components/forms/code-input";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Label } from "@/components/ui/label";
import { useCountdown } from "@/hooks/use-countdown";
import type { AuthFailure } from "@/lib/auth/client";
import { maskEmail } from "@/lib/format";
import { t } from "@/lib/i18n";

type Props = {
  /** The address the code was mailed to; only for display. */
  email: string;
  /** Current digits, owned by the caller so its own form can submit them. */
  value: string;
  onChange: (value: string) => void;
  /** Called with all six digits once the last box is filled. */
  onComplete?: (value: string) => void;
  /** Called when the reader asks for another code. */
  onResend: () => void;
  pending: boolean;
  /** The failure of the last submit or resend, if any. */
  failure: AuthFailure | null;
  /** True when a resend just went out. */
  resent: boolean;
  /** Id of the hint element, for screen readers. */
  hintId?: string;
  /**
   * The code the API just mailed, when it echoed one back.
   *
   * Outside production the start response carries the code, because `EMAIL_BACKEND=console` means
   * a development machine has no mailbox to read it from (ADR-023). Production never sends it, so
   * this line simply does not render there.
   */
  devCode?: string | null;
};

/**
 * The one confirmation surface: a masked address, six boxes and a resend link.
 *
 * The digits are owned by the caller, so the same block works for a plain flow (sign-up) and for
 * one that submits code plus other fields together (password reset). Copy, countdown and attempt
 * handling therefore never drift between the flows (ADR-020).
 */
export function CodeStep({
  email,
  value,
  onChange,
  onComplete,
  onResend,
  pending,
  failure,
  resent,
  hintId = "confirmation-code-hint",
  devCode,
}: Props) {
  const countdown = useCountdown();

  // A rate-limited send answers with `Retry-After`; the countdown keeps the link honest.
  const retryAfter = failure?.retryAfter;
  const startCountdown = countdown.start;
  useEffect(() => {
    if (retryAfter) startCountdown(retryAfter);
  }, [retryAfter, startCountdown]);

  return (
    <div className="flex flex-col gap-(--density-stack)">
      {failure ? (
        <Alert variant="destructive">
          <AlertTitle>{failure.message}</AlertTitle>
          <AlertDescription>{t("auth.codeHelp")}</AlertDescription>
        </Alert>
      ) : null}

      <div className="flex flex-col gap-2">
        <Label htmlFor="confirmation-code">{t("account.confirmCode")}</Label>
        <p className="text-sm text-muted-foreground">
          {t("auth.codeSentTo")}{" "}
          <span className="font-medium text-foreground">{maskEmail(email)}</span>
        </p>
        <CodeInput
          value={value}
          onChange={onChange}
          onComplete={onComplete}
          invalid={Boolean(failure)}
          disabled={pending || countdown.active}
          aria-describedby={hintId}
        />
        <p id={hintId} className="text-xs text-muted-foreground">
          {resent ? t("auth.codeResent") : t("auth.codeExpires")}
        </p>
        {devCode ? (
          <p data-testid="dev-code" className="text-xs text-muted-foreground">
            {t("auth.devCode")}{" "}
            <span className="font-mono tabular-nums text-foreground">{devCode}</span>
          </p>
        ) : null}
      </div>

      <button
        type="button"
        onClick={onResend}
        disabled={pending || countdown.active}
        className="w-fit text-sm text-primary underline-offset-4 hover:underline disabled:opacity-50 disabled:no-underline"
      >
        {countdown.active
          ? `${t("auth.codeResend")} (${countdown.seconds}${t("auth.seconds")})`
          : t("auth.codeResend")}
      </button>
    </div>
  );
}
