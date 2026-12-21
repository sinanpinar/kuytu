"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";

import { FieldMessage } from "@/components/forms/field-message";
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
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { browserApi } from "@/lib/api/client";
import { mutationFailure, type MutationFailure } from "@/lib/api/failure";
import type { AutosaveDraft, StudioChapter } from "@/lib/api/studio";
import { bindServerFieldError } from "@/lib/form-errors";
import { t } from "@/lib/i18n";
import { chapterSchema, parseOptionalNumber, type ChapterValues } from "@/lib/schemas/studio";

type Props = {
  storyId: number;
  chapter?: StudioChapter;
  /** Newer autosave found on the server, offered for recovery. */
  autosave?: AutosaveDraft | null;
};

const AUTOSAVE_DELAY_MS = 2000;

/** Paths this editor renders, so a server error can only land on one of them. */
const CHAPTER_FIELDS = [
  "title",
  "content",
  "contentWarning",
  "ordering",
  "isFree",
  "priceCoins",
] as const satisfies readonly (keyof ChapterValues)[];

/** The request is snake_case, the form is camelCase. */
const CHAPTER_FIELD_ALIASES: Record<string, keyof ChapterValues> = {
  content_warning: "contentWarning",
  is_free: "isFree",
  price_coins: "priceCoins",
};

/** Values of an empty "New chapter" form. */
const EMPTY_CHAPTER_VALUES: ChapterValues = {
  title: "",
  content: "",
  contentWarning: "",
  ordering: "0",
  isFree: true,
  priceCoins: "0",
};

function chapterValues(chapter?: StudioChapter): ChapterValues {
  if (!chapter) return EMPTY_CHAPTER_VALUES;
  return {
    title: chapter.title,
    content: chapter.content,
    contentWarning: chapter.content_warning ?? "",
    ordering: String(chapter.ordering),
    isFree: chapter.is_free,
    priceCoins: String(chapter.price_coins),
  };
}

/**
 * Chapter editor. Text changes only reach the story through "Save chapter"; the autosave
 * endpoint keeps a separate draft copy so a crash or a lost tab does not lose typing.
 */
export function ChapterForm({ storyId, chapter, autosave }: Props) {
  const router = useRouter();
  const [draft, setDraft] = useState<AutosaveDraft | null>(
    autosave && autosave.content !== (chapter?.content ?? "") ? autosave : null,
  );
  const [autosaveState, setAutosaveState] = useState<"idle" | "saving" | "saved">("idle");
  const [pending, setPending] = useState(false);

  const initialValues = chapterValues(chapter);

  const form = useForm<ChapterValues>({
    resolver: zodResolver(chapterSchema),
    defaultValues: initialValues,
  });

  const errors = form.formState.errors;
  const content = useWatch({ control: form.control, name: "content" });
  const isFree = useWatch({ control: form.control, name: "isFree" });

  // Next.js keeps a visited route mounted (hidden) and shows it again with its state intact;
  // only effects are re-mounted. Without this the second visit to "New chapter" would come
  // back pre-filled with the previous chapter's fields. A new-chapter form therefore always
  // starts empty; the editor keeps the author's unsaved text (the autosave banner still
  // offers the server-side draft).
  useEffect(() => {
    if (chapter) return;
    form.reset(EMPTY_CHAPTER_VALUES);
  }, [chapter, form]);

  useEffect(() => {
    if (!chapter || draft !== null) return;
    if (content.trim().length === 0 || content === chapter.content) return;

    const timer = window.setTimeout(async () => {
      setAutosaveState("saving");
      const { response } = await browserApi.POST(
        "/api/v1/stories/{story_id}/chapters/{chapter_id}/autosave",
        {
          params: { path: { story_id: storyId, chapter_id: chapter.id } },
          body: { content },
        },
      );
      setAutosaveState(response.ok ? "saved" : "idle");
    }, AUTOSAVE_DELAY_MS);

    return () => window.clearTimeout(timer);
  }, [content, chapter, draft, storyId]);

  /**
   * One place for a failed save: the backend may name the offending field, in which case the
   * copy goes inline; otherwise a toast reports it.
   */
  function reportFailure(failure: MutationFailure) {
    if (
      bindServerFieldError(
        form.setError,
        failure.field,
        failure.message,
        CHAPTER_FIELDS,
        CHAPTER_FIELD_ALIASES,
      )
    ) {
      return;
    }
    toast.error(failure.message);
  }

  async function submit(values: ChapterValues) {
    setPending(true);
    const body = {
      title: values.title,
      content: values.content,
      content_warning: values.contentWarning || null,
      ordering: parseOptionalNumber(values.ordering),
      is_free: values.isFree,
      price_coins: values.isFree ? 0 : parseOptionalNumber(values.priceCoins),
    };

    try {
      if (chapter) {
        const { error, response } = await browserApi.PATCH(
          "/api/v1/stories/{story_id}/chapters/{chapter_id}",
          { params: { path: { story_id: storyId, chapter_id: chapter.id } }, body },
        );

        if (!response.ok) {
          reportFailure(mutationFailure(response, error));
          return;
        }

        toast.success(t("studio.chapterSaved"));
        setAutosaveState("idle");
        router.refresh();
        return;
      }

      const { data, error, response } = await browserApi.POST(
        "/api/v1/stories/{story_id}/chapters",
        { params: { path: { story_id: storyId } }, body },
      );

      if (!data) {
        reportFailure(mutationFailure(response, error));
        return;
      }

      toast.success(t("studio.chapterSaved"));
      // Leave a clean form behind: this route stays mounted while the next page renders, and
      // its state is restored on the next visit.
      form.reset(EMPTY_CHAPTER_VALUES);
      router.push(`/studio/story/${storyId}`);
    } catch {
      // A thrown request must not leave the button on “Saving…” forever.
      toast.error(t("studio.chapterSaveFailed"));
    } finally {
      setPending(false);
    }
  }

  async function remove() {
    if (!chapter) return;
    setPending(true);
    const { error, response } = await browserApi.DELETE(
      "/api/v1/stories/{story_id}/chapters/{chapter_id}",
      { params: { path: { story_id: storyId, chapter_id: chapter.id } } },
    );

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      setPending(false);
      return;
    }

    toast.success(t("studio.chapterDeleted"));
    router.push(`/studio/story/${storyId}`);
  }

  return (
    <form
      onSubmit={form.handleSubmit(submit)}
      noValidate
      className="flex flex-col gap-(--density-stack)"
    >
      {draft ? (
        <Alert>
          <AlertTitle>{t("studio.draftFoundTitle")}</AlertTitle>
          <AlertDescription className="flex flex-col gap-2">
            <span>{t("studio.draftFoundDescription")}</span>
            <span className="flex gap-2">
              <Button
                type="button"
                size="sm"
                onClick={() => {
                  form.setValue("content", draft.content);
                  setDraft(null);
                  setAutosaveState("idle");
                }}
              >
                {t("studio.restoreDraft")}
              </Button>
              <Button type="button" size="sm" variant="ghost" onClick={() => setDraft(null)}>
                {t("studio.discardDraft")}
              </Button>
            </span>
          </AlertDescription>
        </Alert>
      ) : null}

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="chapter-title">{t("studio.chapterTitleLabel")}</Label>
        <Input
          id="chapter-title"
          aria-invalid={Boolean(errors.title)}
          {...form.register("title")}
        />
        <FieldMessage message={errors.title?.message} />
      </div>

      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <Label htmlFor="chapter-content">{t("studio.chapterContentLabel")}</Label>
          <span className="text-xs text-muted-foreground" aria-live="polite">
            {autosaveState === "saving"
              ? t("studio.autosaveSaving")
              : autosaveState === "saved"
                ? t("studio.autosaveSaved")
                : ""}
          </span>
        </div>
        <Textarea
          id="chapter-content"
          rows={18}
          className="font-serif text-base leading-relaxed"
          aria-invalid={Boolean(errors.content)}
          {...form.register("content")}
        />
        <FieldMessage message={errors.content?.message} />
        <p className="text-xs text-muted-foreground">{t("studio.autosaveNote")}</p>
      </div>

      <div className="grid gap-(--density-gap) sm:grid-cols-2">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="chapter-warning">{t("studio.chapterWarningLabel")}</Label>
          <Input id="chapter-warning" {...form.register("contentWarning")} />
          <FieldMessage message={errors.contentWarning?.message} />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="chapter-ordering">{t("studio.orderingLabel")}</Label>
          <Input
            id="chapter-ordering"
            inputMode="numeric"
            aria-invalid={Boolean(errors.ordering)}
            {...form.register("ordering")}
          />
          <FieldMessage message={errors.ordering?.message} />
          <span className="text-xs text-muted-foreground">{t("studio.orderingHint")}</span>
        </div>
      </div>

      <div className="flex flex-wrap items-end gap-4">
        <span className="flex items-center gap-2">
          <Checkbox
            aria-labelledby="chapter-free-label"
            checked={isFree}
            onCheckedChange={(value) => form.setValue("isFree", value === true)}
          />
          <Label id="chapter-free-label" className="font-normal">
            {t("studio.isFreeLabel")}
          </Label>
        </span>
        {isFree ? null : (
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="chapter-price">{t("studio.priceLabel")}</Label>
            <Input
              id="chapter-price"
              inputMode="numeric"
              className="w-28"
              aria-invalid={Boolean(errors.priceCoins)}
              {...form.register("priceCoins")}
            />
            <FieldMessage message={errors.priceCoins?.message} />
          </div>
        )}
      </div>

      <div className="flex flex-wrap gap-2">
        <Button type="submit" disabled={pending}>
          {pending ? t("studio.saving") : t("studio.saveChapter")}
        </Button>

        {chapter ? (
          <AlertDialog>
            <AlertDialogTrigger
              render={
                <Button type="button" variant="destructive" disabled={pending}>
                  {t("studio.deleteChapter")}
                </Button>
              }
            />
            <AlertDialogContent>
              <AlertDialogHeader>
                <AlertDialogTitle>{t("studio.deleteChapter")}</AlertDialogTitle>
                <AlertDialogDescription>{t("studio.deleteChapterConfirm")}</AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter>
                <AlertDialogCancel>{t("reader.cancel")}</AlertDialogCancel>
                <AlertDialogAction onClick={() => void remove()}>
                  {t("studio.deleteChapter")}
                </AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>
        ) : null}
      </div>
    </form>
  );
}
