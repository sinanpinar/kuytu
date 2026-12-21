"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { PaymentProvider } from "@/lib/api/money";
import { t } from "@/lib/i18n";
import { newIdempotencyKey } from "@/lib/money";
import { cn } from "@/lib/utils";

const PRESETS = [100, 500, 1000, 2500];
const MIN_COINS = 1;
const MAX_COINS = 100_000;

/** Label of one provider button: crypto providers get their own wording. */
function providerLabel(provider: PaymentProvider): string {
  return provider.is_crypto ? t("money.payWithCrypto") : t("money.continueToPayment");
}

/**
 * Creates a coin order and hands the browser to the provider. The price is never guessed: it
 * is whatever the backend puts on the order, and the payment page shows it. The idempotency
 * key is generated once per mount, so a double submit reuses the same order.
 *
 * Which providers exist is decided by `GET /payment-providers`; this component does not know
 * any provider name, and adding a card processor adds a button without touching it.
 */
export function BuyCoinsForm({ providers }: { providers: PaymentProvider[] }) {
  const router = useRouter();
  const [coins, setCoins] = useState("500");
  const [idempotencyKey] = useState(() => newIdempotencyKey());
  const [pending, setPending] = useState<string | null>(null);

  /**
   * A provider that just refused a checkout is reported as unavailable and its button is
   * disabled, so the reader is not sent into a checkout that cannot succeed. The flag expires
   * on its own after a minute; "Try again" re-renders the server snapshot, and the checkout
   * endpoint itself never refuses a retry. A provider without the field is treated as available.
   */
  const isDown = (provider: PaymentProvider) => provider.available === false;
  const firstUsable = providers.find((provider) => !isDown(provider)) ?? providers[0];

  async function submit(provider: PaymentProvider) {
    const amount = Number.parseInt(coins, 10);

    if (!Number.isFinite(amount) || amount < MIN_COINS || amount > MAX_COINS) {
      toast.error(t("money.coinsHint"));
      return;
    }

    setPending(provider.name);
    const { data, error, response } = await browserApi.POST("/api/v1/orders", {
      body: {
        order_type: "coin_purchase",
        coins: amount,
        idempotency_key: idempotencyKey,
        auto_renew: false,
        provider: provider.name,
      },
    });

    if (!data) {
      const failure = mutationFailure(response, error);
      // Re-fetch the provider list so a provider that just failed shows as unavailable, and the
      // reader sees the same sentence the page will show on the next visit.
      toast.error(failure.message);
      setPending(null);
      router.refresh();
      return;
    }

    router.push(`/orders/${data.order.id}`);
    window.location.assign(data.checkout_url);
  }

  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (firstUsable) void submit(firstUsable);
      }}
      className="flex flex-col gap-(--density-stack)"
    >
      <div className="flex flex-wrap gap-2" role="group" aria-label={t("money.coinsLabel")}>
        {PRESETS.map((preset) => (
          <Button
            key={preset}
            type="button"
            variant={coins === String(preset) ? "secondary" : "outline"}
            size="sm"
            onClick={() => setCoins(String(preset))}
          >
            {preset}
          </Button>
        ))}
      </div>

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="coin-amount">{t("money.coinsLabel")}</Label>
        <Input
          id="coin-amount"
          inputMode="numeric"
          className={cn("w-40")}
          value={coins}
          onChange={(event) => setCoins(event.target.value)}
        />
        <span className="text-xs text-muted-foreground">{t("money.coinsHint")}</span>
        <span className="text-xs text-muted-foreground">{t("money.priceHint")}</span>
      </div>

      <div className="flex flex-col gap-2">
        <span className="text-xs text-muted-foreground">{t("money.payWith")}</span>
        <div className="flex flex-wrap items-center gap-2">
          {providers.length === 0 ? (
            <p className="text-sm text-muted-foreground">{t("money.noProviders")}</p>
          ) : (
            providers.map((provider) => (
              <Button
                key={provider.name}
                type={provider === firstUsable ? "submit" : "button"}
                onClick={provider === firstUsable ? undefined : () => void submit(provider)}
                disabled={pending !== null || isDown(provider)}
                variant={provider.is_crypto ? "default" : "outline"}
                className="w-fit"
              >
                {pending === provider.name ? t("money.creatingOrder") : providerLabel(provider)}
              </Button>
            ))
          )}
          {/* The list is a snapshot of the server render; the flag expires on its own. */}
          {providers.some(isDown) ? (
            <Button type="button" variant="ghost" size="sm" onClick={() => router.refresh()}>
              {t("money.retryProviders")}
            </Button>
          ) : null}
        </div>
        {providers.some(isDown) ? (
          <span className="text-xs text-destructive">{t("money.providerUnavailable")}</span>
        ) : (
          <span className="text-xs text-muted-foreground">{t("money.cryptoHint")}</span>
        )}
      </div>
    </form>
  );
}
