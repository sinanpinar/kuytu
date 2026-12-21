"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Loader2Icon } from "lucide-react";
import { useForm, useWatch } from "react-hook-form";

import { FieldMessage } from "@/components/forms/field-message";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { COMMENT_MAX_LENGTH, commentSchema, type CommentValues } from "@/lib/schemas/social";

type Props = {
  /** Placeholder text; also the fallback accessible name of the field. */
  placeholder?: string;
  /** Accessible name when the placeholder alone is ambiguous (a reply, an edit). */
  ariaLabel?: string;
  submitLabel: string;
  pending?: boolean;
  /** Prefilled text for an edit composer. */
  initialContent?: string;
  /** Returns true when the comment was stored, so the form can clear itself. */
  onSubmit: (content: string) => Promise<boolean>;
  onCancel?: () => void;
};

/**
 * One reusable composer for new comments, replies and edits.
 *
 * The accessible name and the submit label are props because a thread can carry several
 * composers at once: the root says "Write a comment" / "Post comment" while a reply says
 * "Write a reply" / "Post reply". Two fields sharing one name is what made the old thread
 * ambiguous — to a screen reader and to a locator (memory-bank/reference/testing.md).
 */
export function CommentComposer({
  placeholder,
  ariaLabel,
  submitLabel,
  pending = false,
  initialContent,
  onSubmit,
  onCancel,
}: Props) {
  const form = useForm<CommentValues>({
    resolver: zodResolver(commentSchema),
    defaultValues: { content: initialContent ?? "" },
  });
  const content = useWatch({ control: form.control, name: "content" }) ?? "";
  const label = ariaLabel ?? placeholder ?? t("comments.placeholder");

  async function submit(values: CommentValues) {
    const stored = await onSubmit(values.content);
    if (stored) form.reset({ content: "" });
  }

  return (
    <form onSubmit={form.handleSubmit(submit)} noValidate className="flex flex-col gap-2">
      <Textarea
        rows={3}
        placeholder={placeholder ?? t("comments.placeholder")}
        aria-label={label}
        aria-invalid={Boolean(form.formState.errors.content)}
        disabled={pending}
        {...form.register("content")}
      />
      <FieldMessage message={form.formState.errors.content?.message} />
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1">
          <Button type="submit" size="sm" disabled={pending}>
            {pending ? <Loader2Icon aria-hidden="true" className="animate-spin" /> : null}
            {submitLabel}
          </Button>
          {onCancel ? (
            <Button type="button" size="sm" variant="ghost" disabled={pending} onClick={onCancel}>
              {t("comments.cancel")}
            </Button>
          ) : null}
        </div>
        <span className="text-xs text-muted-foreground tabular-nums">
          {t("comments.counter", {
            count: formatNumber(content.length),
            max: formatNumber(COMMENT_MAX_LENGTH),
          })}
        </span>
      </div>
    </form>
  );
}
