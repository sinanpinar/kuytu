"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";

import { TaxonomyDetachDialog } from "./taxonomy-detach-dialog";

/**
 * Switch a category or tag on or off, and clear it from the stories that pin it.
 *
 * A record a published story still carries is refused by the backend (409 `CATEGORY_IN_USE` /
 * `TAG_IN_USE`): deactivating it would turn `/category/<slug>` into a 404 for that story. The
 * refusal is shown as-is, and the row's usage count makes it predictable. Once a story carries the
 * record, "Remove from stories" (ADR-040) clears it everywhere so the switch is reachable again.
 * The success paths expire the catalogue cache through the BFF (ADR-036), so the change is visible
 * immediately.
 */
export function TaxonomyRowActions({
  kind,
  id,
  isActive,
  usageCount,
}: {
  kind: "category" | "tag";
  id: number;
  isActive: boolean;
  usageCount: number;
}) {
  const router = useRouter();
  const [pending, setPending] = useState(false);

  async function toggle() {
    setPending(true);
    const result =
      kind === "category"
        ? await browserApi.PATCH("/api/v1/categories/{category_id}", {
            params: { path: { category_id: id } },
            body: { is_active: !isActive },
          })
        : await browserApi.PATCH("/api/v1/tags/{tag_id}", {
            params: { path: { tag_id: id } },
            body: { is_active: !isActive },
          });

    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      setPending(false);
      return;
    }

    toast.success(t(isActive ? "admin.taxonomyDeactivated" : "admin.taxonomyActivated"));
    setPending(false);
    router.refresh();
  }

  return (
    <div className="flex items-center gap-2">
      <Button
        size="xs"
        variant={isActive ? "outline" : "default"}
        disabled={pending}
        onClick={() => void toggle()}
      >
        {isActive ? t("admin.deactivate") : t("admin.activate")}
      </Button>
      {usageCount > 0 ? <TaxonomyDetachDialog kind={kind} id={id} usageCount={usageCount} /> : null}
    </div>
  );
}
