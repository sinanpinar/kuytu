"use client";

import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

/**
 * Trigger the JSON download of everything the reader owns (ADR-030).
 *
 * The endpoint sets `Content-Disposition: attachment`, so a hidden anchor with the URL is enough:
 * the browser handles the download and no payload is held in memory by the app. The request goes
 * through the BFF like every other call, which is what attaches the session cookie.
 */
export async function exportMyData(failureMessage: string): Promise<void> {
  try {
    const response = await fetch("/api/proxy/api/v1/users/me/export", {
      headers: { accept: "application/json" },
      credentials: "same-origin",
    });
    if (!response.ok) {
      toast.error(failureMessage);
      return;
    }

    const blob = await response.blob();
    const disposition = response.headers.get("content-disposition") ?? "";
    const match = /filename="([^"]+)"/.exec(disposition);
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = match?.[1] ?? "kuytu-account.json";
    anchor.rel = "noopener";
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    // Revoking immediately can cancel the download in some browsers; one frame is enough.
    setTimeout(() => URL.revokeObjectURL(url), 1_000);
  } catch {
    toast.error(failureMessage);
  }
}

/** Standalone "Download my data" control for the data section of the account page. */
export function ExportDataButton() {
  const [pending, setPending] = useState(false);

  return (
    <Button
      variant="outline"
      size="sm"
      disabled={pending}
      onClick={async () => {
        setPending(true);
        try {
          await exportMyData(t("account.exportFailed"));
        } finally {
          setPending(false);
        }
      }}
    >
      {t("account.exportAction")}
    </Button>
  );
}
