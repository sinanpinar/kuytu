"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";

/**
 * The mock provider's buttons. They ask the BFF to post a *signed* webhook to the backend, so
 * the order is completed exactly the way a real provider completes it.
 */
export function MockCheckoutActions({ orderId }: { orderId: number }) {
  const router = useRouter();
  const [pending, setPending] = useState<"paid" | "failed" | null>(null);

  async function finish(outcome: "paid" | "failed") {
    setPending(outcome);
    const response = await fetch("/api/checkout/mock", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ orderId, outcome }),
    });

    if (!response.ok) {
      // The route answers with the same error envelope as the rest of the app, so the real
      // reason (expired order, provider disabled, …) reaches the screen.
      const body: unknown = await response.json().catch(() => null);
      toast.error(mutationFailure(response, body).message);
      setPending(null);
      return;
    }

    router.push(`/checkout/result?order_id=${orderId}`);
  }

  return (
    <div className="flex flex-wrap gap-2">
      <Button disabled={pending !== null} onClick={() => void finish("paid")}>
        {t("money.mockPay")}
      </Button>
      <Button variant="outline" disabled={pending !== null} onClick={() => void finish("failed")}>
        {t("money.mockFail")}
      </Button>
    </div>
  );
}
