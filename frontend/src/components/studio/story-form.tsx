"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";

import { FieldMessage } from "@/components/forms/field-message";
import { CategoryPicker } from "@/components/stories/category-picker";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { useStudioHistory } from "@/hooks/use-studio-history";
import { browserApi } from "@/lib/api/client";
import { mutationFailure, type MutationFailure } from "@/lib/api/failure";
import type { StudioStory } from "@/lib/api/studio";
import type { Category } from "@/lib/api/catalog";
import { bindServerFieldError } from "@/lib/form-errors";
import { t } from "@/lib/i18n";
import { storySchema, type StoryValues } from "@/lib/schemas/studio";

type Option = { id: number; name: string };

/** Paths this form renders; `tag_ids` has no input, so it falls back to a toast. */
const STORY_FIELDS = [
  "title",
  "description",
  "categoryIds",
] as const satisfies readonly (keyof StoryValues)[];

/** The request is snake_case, the form is camelCase. */
const STORY_FIELD_ALIASES: Record<string, keyof StoryValues> = {
  category_ids: "categoryIds",
};

type Props = {
  categories: Category[];
  tags: Option[];
  /** Present in edit mode; the form then patches instead of creating. */
  story?: StudioStory;
  editable?: boolean;
};

/**
 * Story details. `StoryResponse` returns the attached tags, so the same checkbox block serves both
 * modes: a new story starts empty, an existing one starts with its own tags checked. The PATCH body
 * always carries `tag_ids`, so unchecking a tag removes it (an omitted field would leave it alone).
 *
 * The checkboxes come from the public catalogue lists, which answer **active records only** — an
 * author therefore cannot see a category or tag that was retired while their draft carried it. The
 * story response still reports the retired record, so the checked set is intersected with what the
 * picker actually renders (B-85): leaving it in would send an id the author could not untick, and
 * the backend refuses an inactive category, so the story became impossible to save at all. The
 * record is dropped here, and approving such a story prunes it too (ADR-041).
 */
export function StoryForm({ categories, tags, story, editable = true }: Props) {
  const router = useRouter();
  const { remember } = useStudioHistory();
  const editing = Boolean(story);
  const visibleCategoryIds = new Set(categories.map((category) => category.id));
  const visibleTagIds = new Set(tags.map((tag) => tag.id));
  const selectedTagIds =
    story?.tags?.map((tag) => tag.id).filter((id) => visibleTagIds.has(id)) ?? [];
  const [tagIds, setTagIds] = useState<number[]>(selectedTagIds);

  const initialValues: StoryValues = {
    title: story?.title ?? "",
    description: story?.description ?? "",
    categoryIds: (story?.categories ?? [])
      .map((category) => category.id)
      .filter((id) => visibleCategoryIds.has(id)),
  };

  const form = useForm<StoryValues>({
    resolver: zodResolver(storySchema),
    defaultValues: initialValues,
  });

  const errors = form.formState.errors;
  const categoryIds = useWatch({ control: form.control, name: "categoryIds" });

  // Next.js restores a visited route with its component state; a "New story" form must not
  // come back with the previous story's title or tags, and the editor must show the tags of the
  // story it currently renders. The tag picker is plain component state, so it is synced here.
  useEffect(() => {
    if (!editing) form.reset(initialValues);
    // eslint-disable-next-line react-hooks/set-state-in-effect
    setTagIds(selectedTagIds);
    // `initialValues` and `selectedTagIds` are derived from `story`, whose id is the key below.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editing, form, story?.id]);

  function rememberStory(data: StudioStory) {
    remember({
      storyId: data.id,
      title: data.title,
      status: data.status,
      updatedAt: new Date().toISOString(),
    });
  }

  /** Bind the backend's message to the input it names, otherwise report it as a toast. */
  function reportFailure(failure: MutationFailure) {
    if (
      bindServerFieldError(
        form.setError,
        failure.field,
        failure.message,
        STORY_FIELDS,
        STORY_FIELD_ALIASES,
      )
    ) {
      return;
    }
    toast.error(failure.message);
  }

  async function submit(values: StoryValues) {
    if (story) {
      const { data, error, response } = await browserApi.PATCH("/api/v1/stories/{story_id}", {
        params: { path: { story_id: story.id } },
        body: {
          title: values.title,
          description: values.description || null,
          // Always sent, like the tags below: the backend treats `null`/absent as "leave them
          // alone", so unchecking the last category used to clear nothing at all.
          category_ids: values.categoryIds,
          // Always sent: the backend treats `null`/absent as "leave the tags alone", so an
          // unchecked tag would silently stay attached. An empty list clears them.
          tag_ids: tagIds,
        },
      });

      if (!data) {
        reportFailure(mutationFailure(response, error));
        return;
      }

      rememberStory(data);
      toast.success(t("studio.saved"));
      router.refresh();
      return;
    }

    const { data, error, response } = await browserApi.POST("/api/v1/stories", {
      body: {
        title: values.title,
        description: values.description || null,
        // Nothing exists yet to clear, so an empty selection may travel as `null` here.
        category_ids: values.categoryIds.length > 0 ? values.categoryIds : null,
        tag_ids: tagIds.length > 0 ? tagIds : null,
        is_ai_generated: false,
      },
    });

    if (!data) {
      reportFailure(mutationFailure(response, error));
      return;
    }

    rememberStory(data);
    router.push(`/studio/story/${data.id}`);
  }

  return (
    <form
      onSubmit={form.handleSubmit(submit)}
      noValidate
      className="flex flex-col gap-(--density-stack)"
    >
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="story-title">{t("studio.titleLabel")}</Label>
        <Input
          id="story-title"
          aria-invalid={Boolean(errors.title)}
          disabled={!editable}
          {...form.register("title")}
        />
        <FieldMessage message={errors.title?.message} />
      </div>

      <div className="flex flex-col gap-1.5">
        <Label htmlFor="story-description">{t("studio.descriptionLabel")}</Label>
        <Textarea
          id="story-description"
          rows={6}
          aria-invalid={Boolean(errors.description)}
          disabled={!editable}
          {...form.register("description")}
        />
        <FieldMessage message={errors.description?.message} />
      </div>

      <div className="flex flex-col gap-1.5">
        <span className="text-sm font-medium">{t("studio.categoriesLabel")}</span>
        <CategoryPicker
          categories={categories}
          selected={categoryIds}
          idPrefix="story-category"
          disabled={!editable}
          onChange={(ids) => form.setValue("categoryIds", ids, { shouldValidate: true })}
        />
        <FieldMessage message={errors.categoryIds?.message} />
      </div>

      <div className="flex flex-col gap-2">
        <Label>{t("studio.tagsLabel")}</Label>
        <div className="flex flex-wrap gap-3">
          {tags.map((tag) => (
            <span key={tag.id} className="flex items-center gap-2 text-sm">
              <Checkbox
                aria-labelledby={`story-tag-${tag.id}-label`}
                checked={tagIds.includes(tag.id)}
                disabled={!editable}
                onCheckedChange={(value) =>
                  setTagIds((current) =>
                    value === true ? [...current, tag.id] : current.filter((id) => id !== tag.id),
                  )
                }
              />
              <Label id={`story-tag-${tag.id}-label`} className="font-normal">
                {tag.name}
              </Label>
            </span>
          ))}
        </div>
        <p className="text-xs text-muted-foreground">{t("studio.tagsHint")}</p>
      </div>

      <p className="text-xs text-muted-foreground">{t("studio.warningsNote")}</p>
      {editing ? null : <p className="text-xs text-muted-foreground">{t("studio.declaration")}</p>}

      {editable ? (
        <Button type="submit" className="w-fit" disabled={form.formState.isSubmitting}>
          {form.formState.isSubmitting
            ? editing
              ? t("studio.saving")
              : t("studio.creating")
            : editing
              ? t("studio.saveStory")
              : t("studio.createStory")}
        </Button>
      ) : null}
    </form>
  );
}
