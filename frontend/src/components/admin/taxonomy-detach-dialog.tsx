"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";

/**
 * Clear a category or tag from every story that carries it (ADR-040).
 *
 * This is the way out of the `409 CATEGORY_IN_USE` / `TAG_IN_USE` refusal: instead of opening each
 * story and unticking the box, one confirmed call detaches the record everywhere. It deliberately
 * does not deactivate — the admin still presses Deactivate afterwards, so retiring a record stays
 * two explicit decisions and the 409 remains the single guard.
 *
 * Drafts are detached too: approving a draft does not re-validate the taxonomy, so a leftover
 * assignment would publish a dead `/category/<slug>` link.
 */
export function TaxonomyDetachDialog({
  kind,
  id,
  usageCount,
}: {
  kind: "category" | "tag";
  id: number;
  usageCount: number;
}) {
  const router = useRouter();
  const [open, setOpen] = useState(false);
  const [pending, setPending] = useState(false);

  async function detach() {
    setPending(true);
    const result =
      kind === "category"
        ? await browserApi.POST("/api/v1/admin/categories/{category_id}/detach", {
            params: { path: { category_id: id } },
          })
        : await browserApi.POST("/api/v1/admin/tags/{tag_id}/detach", {
            params: { path: { tag_id: id } },
          });

    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      setPending(false);
      return;
    }

    const detached = result.data?.detached_stories ?? 0;
    toast.success(detached > 0 ? t("admin.taxonomyDetached") : t("admin.taxonomyDetachNothing"));
    setPending(false);
    setOpen(false);
    router.refresh();
  }

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <Button size="xs" variant="outline" onClick={() => setOpen(true)}>
        {t("admin.taxonomyDetach")}
      </Button>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t("admin.taxonomyDetachTitle")}</DialogTitle>
          <DialogDescription>{t("admin.taxonomyDetachBody")}</DialogDescription>
        </DialogHeader>
        <p className="text-sm text-muted-foreground">
          {t("admin.taxonomyUsage")}: <span className="font-mono">{usageCount}</span>
        </p>
        <DialogFooter>
          <Button variant="outline" disabled={pending} onClick={() => setOpen(false)}>
            {t("admin.taxonomyDetachCancel")}
          </Button>
          <Button disabled={pending} onClick={() => void detach()}>
            {t("admin.taxonomyDetachConfirm")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
