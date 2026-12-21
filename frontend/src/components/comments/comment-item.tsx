"use client";

import { Loader2Icon, MessageSquareIcon, PencilIcon, Trash2Icon } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { AuthorAvatar } from "@/components/author/author-avatar";
import { CommentComposer } from "@/components/comments/comment-composer";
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
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import type { Comment } from "@/lib/api/reader";
import { formatDateTime } from "@/lib/format";
import { t } from "@/lib/i18n";
import { authorPath } from "@/lib/paths";

type Handlers = {
  currentUserId: number | null;
  /** The comment whose edit is in flight, or `null`. */
  pendingEditId: number | null;
  /** The comment whose reply is in flight, or `null`. */
  pendingReplyId: number | null;
  /** The comment whose delete is in flight, or `null`. */
  pendingDeleteId: number | null;
  onReply: (content: string, parentId: number) => Promise<boolean>;
  onEdit: (id: number, content: string) => Promise<boolean>;
  onDelete: (id: number) => Promise<void>;
};

type Props = Handlers & { comment: Comment; replies: Comment[] };

type Identity = { name: string; handle: string | null; href: string | null };

/**
 * `repo::account::anonymise` rewrites a closed account's handle to `deleted_<id>`. That is a
 * marker, not a name, so the thread prints "Deleted account" and drops the profile link.
 */
function isAnonymised(username: string | null): boolean {
  return username !== null && /^deleted_\d+$/.test(username);
}

/** The name, the handle and (when there is a live account) its profile URL. */
function identityOf(comment: Comment): Identity {
  const username = comment.author_username ?? null;
  if (isAnonymised(username)) {
    return { name: t("comments.deletedAuthor"), handle: null, href: null };
  }
  const displayName = comment.author_display_name?.trim() || username;
  return {
    name: displayName ?? t("comments.deletedAuthor"),
    handle: username,
    href: username ? authorPath(comment.author_id, username) : null,
  };
}

/** Name, handle, timestamp and the edited marker — the top line of one comment. */
function CommentHeader({ comment, identity }: { comment: Comment; identity: Identity }) {
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
      {identity.href ? (
        <Link href={identity.href} className="truncate text-sm font-medium hover:underline">
          {identity.name}
        </Link>
      ) : (
        <span className="truncate text-sm font-medium">{identity.name}</span>
      )}
      {identity.handle && identity.handle !== identity.name ? (
        <span className="truncate text-xs text-muted-foreground">@{identity.handle}</span>
      ) : null}
      <time dateTime={comment.created_at} className="text-xs text-muted-foreground tabular-nums">
        {formatDateTime(comment.created_at)}
      </time>
      {comment.is_edited ? (
        <Badge variant="secondary" className="h-4 px-1.5 text-[10px]">
          {t("comments.edited")}
        </Badge>
      ) : null}
    </div>
  );
}

/** One comment row: identity, body, per-row action state and the inline edit composer. */
function CommentRow({
  comment,
  handlers,
  onReply,
  replyOpen = false,
}: {
  comment: Comment;
  handlers: Handlers;
  /** Set for a root comment when the reader may reply; replies carry one level only. */
  onReply?: () => void;
  replyOpen?: boolean;
}) {
  const [editing, setEditing] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const identity = identityOf(comment);
  const own = handlers.currentUserId !== null && comment.author_id === handlers.currentUserId;
  const saving = handlers.pendingEditId === comment.id;
  const deleting = handlers.pendingDeleteId === comment.id;

  return (
    <div className="flex gap-3">
      <AuthorAvatar name={identity.name} size="sm" className="mt-0.5" />
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
        <div className="flex flex-wrap items-start gap-x-2 gap-y-1">
          <CommentHeader comment={comment} identity={identity} />
          <div className="ml-auto flex shrink-0 items-center gap-0.5">
            {onReply && !replyOpen && !editing ? (
              <Button size="xs" variant="ghost" onClick={onReply}>
                <MessageSquareIcon aria-hidden="true" />
                {t("comments.reply")}
              </Button>
            ) : null}
            {own && !editing ? (
              <>
                <Button size="xs" variant="ghost" onClick={() => setEditing(true)}>
                  <PencilIcon aria-hidden="true" />
                  {t("comments.edit")}
                </Button>
                <Button
                  size="xs"
                  variant="ghost"
                  className="hover:text-destructive"
                  disabled={deleting}
                  onClick={() => setConfirming(true)}
                >
                  {deleting ? (
                    <Loader2Icon aria-hidden="true" className="animate-spin" />
                  ) : (
                    <Trash2Icon aria-hidden="true" />
                  )}
                  {t("comments.delete")}
                </Button>
              </>
            ) : null}
          </div>
        </div>

        {editing ? (
          <CommentComposer
            ariaLabel={t("comments.editPlaceholder")}
            placeholder={t("comments.editPlaceholder")}
            submitLabel={t("comments.save")}
            pending={saving}
            initialContent={comment.content}
            onSubmit={async (content) => {
              const saved = await handlers.onEdit(comment.id, content);
              if (saved) setEditing(false);
              return saved;
            }}
            onCancel={() => setEditing(false)}
          />
        ) : (
          <p className="text-sm leading-relaxed break-words whitespace-pre-wrap">
            {comment.content}
          </p>
        )}
      </div>

      {/* Deleting is destructive and the API also removes the replies, so it asks first. */}
      <AlertDialog
        open={confirming}
        onOpenChange={(open) => {
          if (!open && !deleting) setConfirming(false);
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("comments.deleteTitle")}</AlertDialogTitle>
            <AlertDialogDescription>{t("comments.deleteConfirm")}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={deleting}>{t("comments.cancel")}</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              disabled={deleting}
              onClick={() => void handlers.onDelete(comment.id)}
            >
              {deleting ? <Loader2Icon aria-hidden="true" className="animate-spin" /> : null}
              {t("comments.delete")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

/** A comment with its first-level replies; only the author sees edit and delete. */
export function CommentItem({ comment, replies, ...handlers }: Props) {
  const [replying, setReplying] = useState(false);
  const signedIn = handlers.currentUserId !== null;
  const replyPending = handlers.pendingReplyId === comment.id;

  return (
    <li className="flex flex-col gap-3 py-4 first:pt-0 last:pb-0">
      <CommentRow
        comment={comment}
        handlers={handlers}
        onReply={signedIn ? () => setReplying(true) : undefined}
        replyOpen={replying}
      />

      {replying ? (
        <div className="sm:ml-11">
          <CommentComposer
            ariaLabel={t("comments.replyPlaceholder")}
            placeholder={t("comments.replyPlaceholder")}
            submitLabel={t("comments.replySubmit")}
            pending={replyPending}
            onSubmit={async (content) => {
              const stored = await handlers.onReply(content, comment.id);
              if (stored) setReplying(false);
              return stored;
            }}
            onCancel={() => setReplying(false)}
          />
        </div>
      ) : null}

      {replies.length > 0 ? (
        <ul className="flex flex-col gap-3 border-border pl-4 sm:ml-11 sm:border-l sm:pl-5">
          {replies.map((reply) => (
            <li key={reply.id}>
              <CommentRow comment={reply} handlers={handlers} />
            </li>
          ))}
        </ul>
      ) : null}
    </li>
  );
}
