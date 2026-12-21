"use client";

import { useRouter } from "next/navigation";
import Link from "next/link";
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
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/select-field";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { AutomationStatus, ServiceAccount } from "@/lib/api/admin";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";

const MODES = [
  { value: "off", label: t("admin.modeOff") },
  { value: "shadow", label: t("admin.modeShadow") },
  { value: "assist", label: t("admin.modeAssist") },
  { value: "auto", label: t("admin.modeAuto") },
];

type Props = {
  status: AutomationStatus;
  accounts: ServiceAccount[];
};

/** Mode switch, delivery health and key revocation for `/admin/automation`. */
export function AutomationConsole({ status, accounts }: Props) {
  const router = useRouter();
  const [mode, setMode] = useState(status.mode);
  const [pending, setPending] = useState<string | null>(null);
  const [confirmOpen, setConfirmOpen] = useState(false);

  async function saveMode() {
    setConfirmOpen(false);
    setPending("mode");
    const result = await browserApi.PATCH("/api/v1/admin/automation/mode", {
      body: { mode: mode as "off" | "shadow" | "assist" | "auto" },
    });
    setPending(null);
    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      return;
    }
    toast.success(t("admin.modeChanged"));
    router.refresh();
  }

  async function revoke(accountId: number, keyId: number) {
    setPending(`key-${keyId}`);
    const result = await browserApi.POST(
      "/api/v1/admin/service-accounts/{account_id}/keys/{key_id}/revoke",
      { params: { path: { account_id: accountId, key_id: keyId } } },
    );
    setPending(null);
    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      return;
    }
    toast.success(t("admin.revokedDone"));
    router.refresh();
  }

  return (
    <>
      <section className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)">
        <h2 className="font-heading text-lg font-medium">{t("admin.mode")}</h2>
        <p className="text-sm text-muted-foreground">{t("admin.modeDescription")}</p>
        <div className="flex flex-wrap items-end gap-2">
          <div className="flex min-w-48 flex-col gap-1">
            <SelectField
              id="automation-mode"
              value={mode}
              onChange={setMode}
              options={MODES}
              className="h-9 rounded-lg px-2"
            />
          </div>
          <Button
            size="sm"
            disabled={pending !== null || mode === status.mode}
            onClick={() => setConfirmOpen(true)}
          >
            {t("admin.save")}
          </Button>
          <AlertDialog open={confirmOpen} onOpenChange={setConfirmOpen}>
            <AlertDialogContent>
              <AlertDialogHeader>
                <AlertDialogTitle>{t("admin.modeConfirmTitle")}</AlertDialogTitle>
                <AlertDialogDescription>{t("admin.modeConfirmDescription")}</AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter>
                <AlertDialogCancel>{t("admin.cancel")}</AlertDialogCancel>
                <AlertDialogAction onClick={() => void saveMode()}>
                  {t("admin.modeConfirmAction")}
                </AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>
          <span className="text-xs text-muted-foreground">
            {status.mode_updated_at ? formatDate(status.mode_updated_at) : t("admin.never")}
          </span>
        </div>
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
          <span>
            {t("admin.n8nEnabled")}: {status.n8n_enabled ? t("admin.enabled") : t("admin.disabled")}
          </span>
          <span className="truncate">
            {t("admin.webhookStorySubmitted")}:{" "}
            <span className="font-mono">{status.webhook_base_url || "—"}</span>
          </span>
        </div>
        {status.outbox.failed > 0 || status.outbox.dead_24h > 0 ? (
          <Link
            href="/admin/automation?status=failed"
            className="rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-xs text-amber-700 dark:text-amber-400"
          >
            {t("admin.deliveryAttention")
              .replace("{failed}", String(status.outbox.failed))
              .replace("{dead}", String(status.outbox.dead_24h))}
          </Link>
        ) : (
          <p className="text-xs text-muted-foreground">{t("admin.deliveryHealthy")}</p>
        )}
      </section>

      <section className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)">
        <h2 className="font-heading text-lg font-medium">{t("admin.serviceAccountsTitle")}</h2>
        <p className="text-sm text-muted-foreground">{t("admin.serviceAccountsDescription")}</p>
        {accounts.length === 0 ? (
          <p className="text-sm text-muted-foreground">{t("admin.noServiceAccounts")}</p>
        ) : (
          <ul className="flex flex-col gap-3">
            {accounts.map((account) => (
              <li
                key={account.id}
                className="flex flex-col gap-2 rounded-lg border border-border p-2"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-heading text-sm font-medium">{account.name}</span>
                  <span className="text-xs text-muted-foreground">
                    {t("admin.keyScopes")}: {account.scopes.join(", ")}
                  </span>
                </div>
                <ul className="flex flex-col gap-1">
                  {account.keys.map((key) => (
                    <li
                      key={key.id}
                      className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground"
                    >
                      <span className="font-mono">{key.prefix}</span>
                      <span>
                        {t("admin.keyLastUsed")}:{" "}
                        {key.last_used_at ? formatDate(key.last_used_at) : "—"}
                      </span>
                      {key.last_used_ip ? <span>{key.last_used_ip}</span> : null}
                      {key.revoked_at ? (
                        <span className="text-destructive">{t("admin.keyRevoked")}</span>
                      ) : (
                        <Button
                          size="sm"
                          variant="outline"
                          disabled={pending !== null}
                          onClick={() => void revoke(account.id, key.id)}
                        >
                          {t("admin.revoke")}
                        </Button>
                      )}
                    </li>
                  ))}
                </ul>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)">
        <h2 className="font-heading text-lg font-medium">{t("admin.decisionsTitle")}</h2>
        <p className="text-sm text-muted-foreground">{t("admin.decisionsDescription")}</p>
        {status.recent_automated_decisions.length === 0 ? (
          <p className="text-sm text-muted-foreground">{t("admin.noDecisions")}</p>
        ) : (
          <ul className="flex flex-col gap-1 text-xs">
            {status.recent_automated_decisions.map((decision) => (
              <li key={decision.review_id} className="flex flex-wrap items-center gap-2">
                <span className="rounded-full border border-border px-2 py-0.5">
                  {decision.decision}
                </span>
                <span className="font-mono">
                  {decision.target_type} #{decision.target_id}
                </span>
                <span className="text-muted-foreground">
                  {decision.confidence != null ? `${Math.round(decision.confidence * 100)}%` : "—"}
                </span>
                <span className="text-muted-foreground">{formatDate(decision.created_at)}</span>
              </li>
            ))}
          </ul>
        )}
        <p className="text-sm">
          {t("admin.agreementRate")}:{" "}
          {status.agreement.rate != null ? `${Math.round(status.agreement.rate * 100)}%` : "—"} ·{" "}
          {status.agreement.compared} {t("admin.agreementCompared")}
        </p>
      </section>
    </>
  );
}
