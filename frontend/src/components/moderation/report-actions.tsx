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
import { t } from "@/lib/i18n";
import { REPORT_STATUS, presentStatus } from "@/lib/status";

const STATUSES = {
  content: ["open", "reviewing", "resolved", "dismissed"],
  copyright: ["open", "reviewing", "takedown", "dismissed"],
  error: ["open", "fixed", "dismissed"],
} as const;

const PATHS = {
  content: "/api/v1/reports/content/{report_id}",
  copyright: "/api/v1/reports/copyright/{report_id}",
  error: "/api/v1/reports/error/{report_id}",
} as const;

type Props = {
  kind: keyof typeof STATUSES;
  reportId: number;
  status: string;
  note: string | null;
};

/** Status and resolution note for one report; the list is re-rendered from the server. */
export function ReportActions({ kind, reportId, status, note }: Props) {
  const router = useRouter();
  const [nextStatus, setNextStatus] = useState(status);
  const [resolution, setResolution] = useState(note ?? "");
  const [pending, setPending] = useState(false);

  async function save() {
    setPending(true);
    const { error, response } = await browserApi.PATCH(PATHS[kind], {
      params: { path: { report_id: reportId } },
      body: { status: nextStatus, resolution_note: resolution || null },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("moderation.saved"));
    setPending(false);
    router.refresh();
  }

  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-end gap-2">
        <div className="flex flex-col gap-1">
          <Label htmlFor={`report-status-${reportId}`}>{t("moderation.status")}</Label>
          <SelectField
            id={`report-status-${reportId}`}
            className="h-8 rounded-lg px-2"
            value={nextStatus}
            onChange={setNextStatus}
            options={STATUSES[kind].map((option) => ({
              value: option,
              label: presentStatus(REPORT_STATUS, option).label,
            }))}
          />
        </div>
        <div className="flex min-w-48 flex-1 flex-col gap-1">
          <Label htmlFor={`report-note-${reportId}`}>{t("moderation.resolutionNote")}</Label>
          <Input
            id={`report-note-${reportId}`}
            value={resolution}
            onChange={(event) => setResolution(event.target.value)}
          />
        </div>
        <Button size="sm" disabled={pending} onClick={() => void save()}>
          {t("moderation.save")}
        </Button>
      </div>
    </div>
  );
}
