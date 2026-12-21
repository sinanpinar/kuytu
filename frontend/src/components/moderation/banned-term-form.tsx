"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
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
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";

/** Adds a banned term; the page lists them and offers a delete button per row. */
export function BannedTermForm() {
  const router = useRouter();
  const [term, setTerm] = useState("");
  const [isRegex, setIsRegex] = useState(false);
  const [pending, setPending] = useState(false);

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (term.trim().length === 0) return;

    setPending(true);
    const { error, response } = await browserApi.POST("/api/v1/admin/banned-terms", {
      body: { term: term.trim(), is_regex: isRegex },
    });

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("moderation.saved"));
    setTerm("");
    setIsRegex(false);
    setPending(false);
    router.refresh();
  }

  return (
    <form onSubmit={submit} className="flex flex-wrap items-end gap-3">
      <div className="flex min-w-48 flex-1 flex-col gap-1.5">
        <Label htmlFor="banned-term">{t("moderation.term")}</Label>
        <Input id="banned-term" value={term} onChange={(event) => setTerm(event.target.value)} />
      </div>
      <span className="flex items-center gap-2">
        <Checkbox
          aria-labelledby="banned-term-regex-label"
          checked={isRegex}
          onCheckedChange={(value) => setIsRegex(value === true)}
        />
        <Label id="banned-term-regex-label" className="font-normal">
          {t("moderation.isRegex")}
        </Label>
      </span>
      <Button type="submit" size="sm" disabled={pending || term.trim().length === 0}>
        {t("moderation.addTerm")}
      </Button>
    </form>
  );
}

/**
 * Delete one banned term. A deleted term is gone for good, so the button opens the shared
 * confirmation dialog instead of removing on the first click (ADR-141).
 */
export function DeleteTermButton({ termId, term }: { termId: number; term: string }) {
  const router = useRouter();
  const [pending, setPending] = useState(false);

  async function remove() {
    setPending(true);
    const { error, response } = await browserApi.DELETE("/api/v1/admin/banned-terms/{term_id}", {
      params: { path: { term_id: termId } },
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
    <AlertDialog>
      <AlertDialogTrigger
        render={
          <Button size="xs" variant="ghost" disabled={pending}>
            {t("moderation.deleteTerm")}
          </Button>
        }
      />
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{t("moderation.termDeleteTitle")}</AlertDialogTitle>
          <AlertDialogDescription>{t("moderation.termDeleteDescription")}</AlertDialogDescription>
        </AlertDialogHeader>
        <p className="rounded-lg bg-muted px-2.5 py-1.5 font-mono text-xs">{term}</p>
        <AlertDialogFooter>
          <AlertDialogCancel>{t("reader.cancel")}</AlertDialogCancel>
          <AlertDialogAction disabled={pending} onClick={() => void remove()}>
            {t("moderation.termDeleteConfirm")}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
