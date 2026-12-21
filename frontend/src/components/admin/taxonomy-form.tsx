"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";

/** `Some Name (x)` → `some-name`; empty input yields "", which the form refuses to submit. */
function slugify(value: string): string {
  return value
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/(^-|-$)+/g, "")
    .slice(0, 120);
}

type Kind = "category" | "tag";

/**
 * Create a category or a tag.
 *
 * The slug is suggested from the name but stays editable: it is the public URL
 * (`/category/<slug>`, `/tag/<slug>`), so the author of a record decides it — with the hint that
 * changing it later breaks the old landing-page link.
 */
export function TaxonomyForm({ kind }: { kind: Kind }) {
  const router = useRouter();
  const [name, setName] = useState("");
  const [slug, setSlug] = useState("");
  const [slugTouched, setSlugTouched] = useState(false);
  const [description, setDescription] = useState("");
  const [pending, setPending] = useState(false);

  const effectiveSlug = slugTouched ? slug : slugify(name);
  const ready = name.trim().length > 0 && /^[a-z0-9-]+$/.test(effectiveSlug);

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!ready) return;
    setPending(true);

    const result =
      kind === "category"
        ? await browserApi.POST("/api/v1/categories", {
            body: {
              name: name.trim(),
              slug: effectiveSlug,
              description: description.trim() || null,
            },
          })
        : await browserApi.POST("/api/v1/tags", {
            body: { name: name.trim(), slug: effectiveSlug },
          });

    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      setPending(false);
      return;
    }

    toast.success(t("admin.taxonomyCreated"));
    setName("");
    setSlug("");
    setSlugTouched(false);
    setDescription("");
    setPending(false);
    router.refresh();
  }

  return (
    <form onSubmit={submit} className="flex flex-wrap items-end gap-3">
      <div className="flex min-w-48 flex-1 flex-col gap-1.5">
        <Label htmlFor={`${kind}-name`}>{t("admin.taxonomyName")}</Label>
        <Input
          id={`${kind}-name`}
          value={name}
          onChange={(event) => setName(event.target.value)}
          required
        />
      </div>
      <div className="flex min-w-40 flex-col gap-1.5">
        <Label htmlFor={`${kind}-slug`}>{t("admin.taxonomySlug")}</Label>
        <Input
          id={`${kind}-slug`}
          value={effectiveSlug}
          onChange={(event) => {
            setSlugTouched(true);
            setSlug(event.target.value);
          }}
        />
      </div>
      {kind === "category" ? (
        <div className="flex min-w-48 flex-1 flex-col gap-1.5">
          <Label htmlFor="category-description">{t("admin.taxonomyDescriptionLabel")}</Label>
          <Input
            id="category-description"
            value={description}
            onChange={(event) => setDescription(event.target.value)}
          />
        </div>
      ) : null}
      <Button type="submit" size="sm" disabled={pending || !ready}>
        {kind === "category" ? t("admin.createCategory") : t("admin.createTag")}
      </Button>
    </form>
  );
}
