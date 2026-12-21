"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { components } from "@/lib/api/types";
import { t } from "@/lib/i18n";

type PlanBody = components["schemas"]["SubscriptionPlanCreate"];

/** Creates a plan. Benefits are a JSON object; invalid JSON is rejected before the request. */
export function PlanForm() {
  const router = useRouter();
  const [name, setName] = useState("");
  const [coinPrice, setCoinPrice] = useState("");
  const [durationDays, setDurationDays] = useState("30");
  const [benefits, setBenefits] = useState('{"no_ads": true}');
  const [pending, setPending] = useState(false);

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();

    let parsedBenefits: unknown = null;
    if (benefits.trim().length > 0) {
      try {
        parsedBenefits = JSON.parse(benefits);
      } catch {
        toast.error(t("errors.VALIDATION_ERROR"));
        return;
      }
    }

    setPending(true);
    const body = {
      name: name.trim(),
      price: Number.parseInt(coinPrice, 10) || 0,
      duration_days: Number.parseInt(durationDays, 10) || 30,
      benefits: (parsedBenefits ?? null) as PlanBody["benefits"],
      is_active: true,
    } satisfies PlanBody;

    const { error, response } = await browserApi.POST("/api/v1/admin/subscription-plans", { body });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("admin.created"));
    setName("");
    setCoinPrice("");
    setPending(false);
    router.refresh();
  }

  return (
    <form onSubmit={submit} className="flex flex-col gap-3">
      <div className="grid gap-3 sm:grid-cols-3">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="plan-name">{t("admin.name")}</Label>
          <Input
            id="plan-name"
            value={name}
            onChange={(event) => setName(event.target.value)}
            required
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="plan-coin-price">{t("admin.coinPrice")}</Label>
          <Input
            id="plan-coin-price"
            inputMode="numeric"
            value={coinPrice}
            onChange={(event) => setCoinPrice(event.target.value)}
            required
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="plan-duration">{t("admin.durationDays")}</Label>
          <Input
            id="plan-duration"
            inputMode="numeric"
            value={durationDays}
            onChange={(event) => setDurationDays(event.target.value)}
          />
        </div>
      </div>

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="plan-benefits">{t("admin.benefits")}</Label>
        <Textarea
          id="plan-benefits"
          rows={2}
          value={benefits}
          onChange={(event) => setBenefits(event.target.value)}
        />
        <span className="text-xs text-muted-foreground">{t("admin.benefitsHint")}</span>
      </div>

      <Button type="submit" size="sm" className="w-fit" disabled={pending}>
        {t("admin.create")}
      </Button>
    </form>
  );
}

/** Activate or deactivate a plan without deleting it (existing subscriptions keep working). */
export function PlanToggle({ planId, isActive }: { planId: number; isActive: boolean }) {
  const router = useRouter();
  const [pending, setPending] = useState(false);

  async function toggle() {
    setPending(true);
    const { error, response } = await browserApi.PATCH(
      "/api/v1/admin/subscription-plans/{plan_id}",
      { params: { path: { plan_id: planId } }, body: { is_active: !isActive } },
    );

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    setPending(false);
    router.refresh();
  }

  return (
    <Button size="xs" variant="outline" disabled={pending} onClick={() => void toggle()}>
      {isActive ? t("admin.deactivate") : t("admin.activate")}
    </Button>
  );
}
