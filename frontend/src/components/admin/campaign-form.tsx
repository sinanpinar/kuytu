"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { SelectField } from "@/components/ui/select-field";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { AdPlacement } from "@/lib/api/admin";
import { t } from "@/lib/i18n";

/** Creates a campaign for one placement. Limits of 0 mean "unlimited" on the backend. */
export function CampaignForm({ placements }: { placements: AdPlacement[] }) {
  const router = useRouter();
  const [placementId, setPlacementId] = useState(String(placements[0]?.id ?? ""));
  const [title, setTitle] = useState("");
  const [targetUrl, setTargetUrl] = useState("");
  const [textHtml, setTextHtml] = useState("");
  const [impressionLimit, setImpressionLimit] = useState("0");
  const [clickLimit, setClickLimit] = useState("0");
  const [pending, setPending] = useState(false);

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();

    setPending(true);
    const { error, response } = await browserApi.POST("/api/v1/admin/ad-campaigns", {
      body: {
        title: title.trim(),
        placement_id: Number.parseInt(placementId, 10),
        target_url: targetUrl.trim(),
        text_html: textHtml.trim(),
        impression_limit: Number.parseInt(impressionLimit, 10) || 0,
        click_limit: Number.parseInt(clickLimit, 10) || 0,
        is_active: true,
      },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("admin.created"));
    setTitle("");
    setTargetUrl("");
    setTextHtml("");
    setPending(false);
    router.refresh();
  }

  return (
    <form onSubmit={submit} className="flex flex-col gap-3">
      <div className="grid gap-3 sm:grid-cols-2">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="campaign-title">{t("studio.titleLabel")}</Label>
          <Input
            id="campaign-title"
            value={title}
            onChange={(event) => setTitle(event.target.value)}
            required
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="campaign-placement">{t("admin.placement")}</Label>
          <SelectField
            id="campaign-placement"
            value={placementId}
            onChange={setPlacementId}
            options={placements.map((placement) => ({
              value: String(placement.id),
              label: `${placement.name} (${placement.location})`,
            }))}
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="campaign-url">{t("admin.targetUrl")}</Label>
          <Input
            id="campaign-url"
            value={targetUrl}
            onChange={(event) => setTargetUrl(event.target.value)}
            required
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="campaign-html">{t("admin.textHtml")}</Label>
          <Input
            id="campaign-html"
            value={textHtml}
            onChange={(event) => setTextHtml(event.target.value)}
            required
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="campaign-impressions">{t("admin.impressionLimit")}</Label>
          <Input
            id="campaign-impressions"
            inputMode="numeric"
            value={impressionLimit}
            onChange={(event) => setImpressionLimit(event.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="campaign-clicks">{t("admin.clickLimit")}</Label>
          <Input
            id="campaign-clicks"
            inputMode="numeric"
            value={clickLimit}
            onChange={(event) => setClickLimit(event.target.value)}
          />
        </div>
      </div>

      <Button type="submit" size="sm" className="w-fit" disabled={pending}>
        {t("admin.createCampaign")}
      </Button>
    </form>
  );
}

/** Flushes the in-memory ad counters into the database. */
export function FlushCountersButton() {
  const router = useRouter();
  const [pending, setPending] = useState(false);

  async function flush() {
    setPending(true);
    const { error, response } = await browserApi.POST("/api/v1/admin/ads/flush");

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("admin.flushed"));
    setPending(false);
    router.refresh();
  }

  return (
    <Button size="sm" variant="outline" disabled={pending} onClick={() => void flush()}>
      {t("admin.flush")}
    </Button>
  );
}
