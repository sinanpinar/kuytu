"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";

/** A chapter of a published story is submitted on its own (B-35 / N-20). */
export function SubmitChapterButton({
  storyId,
  chapterId,
}: {
  storyId: number;
  chapterId: number;
}) {
  const router = useRouter();
  const [pending, setPending] = useState(false);

  async function submit() {
    setPending(true);
    const { error, response } = await browserApi.POST(
      "/api/v1/stories/{story_id}/chapters/{chapter_id}/submit",
      { params: { path: { story_id: storyId, chapter_id: chapterId } } },
    );
    setPending(false);
    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      return;
    }
    toast.success(t("studio.submitted"));
    router.refresh();
  }

  return (
    <Button size="sm" disabled={pending} onClick={() => void submit()}>
      {pending ? t("studio.saving") : t("studio.submitForReview")}
    </Button>
  );
}
