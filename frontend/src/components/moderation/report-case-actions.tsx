"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { SelectField } from "@/components/ui/select-field";
import { Textarea } from "@/components/ui/textarea";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { ReportUpdate } from "@/lib/api/moderation";
import { t } from "@/lib/i18n";
import { REPORT_STATUS, presentStatus } from "@/lib/status";

type Kind = "content" | "copyright" | "error";

const STATUSES: Record<Kind, string[]> = {
  content: ["open", "reviewing", "resolved", "dismissed"],
  copyright: ["open", "reviewing", "takedown", "dismissed"],
  error: ["open", "fixed", "dismissed"],
};

type Props = {
  kind: Kind;
  reportId: number;
  status: string;
  assignedToId: number | null;
  userId: number | null;
  /** The stored resolution note, so the field starts with what the report already says. */
  resolutionNote?: string | null;
};

/** Assign / note / resolve for one report (a human action; copyright is never automatic). */
export function ReportCaseActions({
  kind,
  reportId,
  status,
  assignedToId,
  userId,
  resolutionNote = null,
}: Props) {
  const router = useRouter();
  const [nextStatus, setNextStatus] = useState(status);
  const [resolution, setResolution] = useState(resolutionNote ?? "");
  const [note, setNote] = useState("");
  const [pending, setPending] = useState<string | null>(null);

  async function patch(body: ReportUpdate, key: string) {
    setPending(key);
    const result =
      kind === "content"
        ? await browserApi.PATCH("/api/v1/reports/content/{report_id}", {
            params: { path: { report_id: reportId } },
            body,
          })
        : kind === "copyright"
          ? await browserApi.PATCH("/api/v1/reports/copyright/{report_id}", {
              params: { path: { report_id: reportId } },
              body,
            })
          : await browserApi.PATCH("/api/v1/reports/error/{report_id}", {
              params: { path: { report_id: reportId } },
              body,
            });
    setPending(null);
    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      return false;
    }
    toast.success(t("moderation.saved"));
    router.refresh();
    return true;
  }

  async function addNote() {
    if (!note.trim()) return;
    setPending("note");
    const result = await browserApi.POST("/api/v1/moderation/notes", {
      body: {
        target_type: "report",
        target_id: reportId,
        report_kind: kind,
        kind: "note",
        body: note.trim(),
      },
    });
    setPending(null);
    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      return;
    }
    setNote("");
    toast.success(t("moderation.noteAdded"));
    router.refresh();
  }

  const mine = userId !== null && assignedToId === userId;

  return (
    <div className="flex flex-col gap-4 rounded-xl border border-border p-(--density-inset)">
      <div className="flex flex-wrap items-center gap-2">
        {assignedToId === null ? (
          <Button
            size="sm"
            disabled={pending !== null || userId === null}
            onClick={() => void patch({ assigned_to_id: userId }, "assign")}
          >
            {t("moderation.claim")}
          </Button>
        ) : mine ? (
          <Button
            size="sm"
            variant="outline"
            disabled={pending !== null}
            onClick={() => void patch({ assigned_to_id: null }, "release")}
          >
            {t("moderation.release")}
          </Button>
        ) : null}
        <span className="text-xs text-muted-foreground">
          {assignedToId
            ? `${t("moderation.claimedBy")} #${assignedToId}`
            : t("moderation.assignedUnassigned")}
          {mine ? ` · ${t("moderation.assignedToYou")}` : ""}
        </span>
      </div>

      <div className="flex flex-wrap items-end gap-2">
        <div className="flex flex-col gap-1">
          <Label htmlFor={`report-status-${reportId}`}>{t("moderation.status")}</Label>
          <SelectField
            id={`report-status-${reportId}`}
            value={nextStatus}
            onChange={setNextStatus}
            options={STATUSES[kind].map((option) => ({
              value: option,
              label: presentStatus(REPORT_STATUS, option).label,
            }))}
            className="h-9 rounded-lg px-2"
          />
        </div>
        <div className="flex min-w-48 flex-1 flex-col gap-1">
          <Label htmlFor={`report-resolution-${reportId}`}>{t("moderation.resolutionNote")}</Label>
          <Input
            id={`report-resolution-${reportId}`}
            value={resolution}
            onChange={(event) => setResolution(event.target.value)}
          />
        </div>
        <Button
          size="sm"
          disabled={pending !== null}
          onClick={() =>
            void patch({ status: nextStatus, resolution_note: resolution || null }, "resolve")
          }
        >
          {t("moderation.save")}
        </Button>
      </div>

      <div className="flex flex-col gap-1">
        <Label htmlFor={`report-note-${reportId}`}>{t("moderation.notes")}</Label>
        <Textarea
          id={`report-note-${reportId}`}
          value={note}
          placeholder={t("moderation.notePlaceholder")}
          onChange={(event) => setNote(event.target.value)}
        />
        <div>
          <Button
            size="sm"
            variant="outline"
            disabled={pending !== null || !note.trim()}
            onClick={() => void addNote()}
          >
            {t("moderation.addNote")}
          </Button>
        </div>
      </div>
    </div>
  );
}
