"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { AdCampaign } from "@/lib/api/admin";
import { t } from "@/lib/i18n";

/**
 * Pause or resume one ad campaign (`PATCH /admin/ad-campaigns/{id}`).
 *
 * The endpoint existed from the start but nothing in the admin page reached it, so a campaign
 * could be created and never switched off — an operator had to edit the row by hand. The counters
 * are untouched either way; `is_active` only decides whether the campaign is served.
 */
export function CampaignRowActions({ campaign }: { campaign: AdCampaign }) {
  const router = useRouter();
  const [pending, setPending] = useState(false);

  const pausing = campaign.is_active;

  async function toggle() {
    setPending(true);
    const { error, response } = await browserApi.PATCH("/api/v1/admin/ad-campaigns/{campaign_id}", {
      params: { path: { campaign_id: campaign.id } },
      body: { is_active: !campaign.is_active },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t(pausing ? "admin.campaignPaused" : "admin.campaignResumed"));
    setPending(false);
    router.refresh();
  }

  return (
    <AlertDialog>
      <AlertDialogTrigger
        render={
          <Button size="xs" variant={pausing ? "outline" : "default"} disabled={pending}>
            {pausing ? t("admin.pauseCampaign") : t("admin.resumeCampaign")}
          </Button>
        }
      />
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>
            {t(pausing ? "admin.pauseCampaignTitle" : "admin.resumeCampaignTitle")}
          </AlertDialogTitle>
          <AlertDialogDescription>
            {t(pausing ? "admin.pauseCampaignDescription" : "admin.resumeCampaignDescription")}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>{t("reader.cancel")}</AlertDialogCancel>
          <AlertDialogAction onClick={() => void toggle()}>
            {t(pausing ? "admin.pauseCampaignConfirm" : "admin.resumeCampaignConfirm")}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
