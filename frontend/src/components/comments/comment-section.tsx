"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Loader2Icon, MessageSquareIcon, TriangleAlertIcon } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";

import { AuthorAvatar } from "@/components/author/author-avatar";
import { CommentComposer } from "@/components/comments/comment-composer";
import { CommentItem } from "@/components/comments/comment-item";
import { EmptyState } from "@/components/feedback/empty-state";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { SectionCard } from "@/components/ui/section-card";
import { Skeleton } from "@/components/ui/skeleton";
import { useSession } from "@/hooks/use-session";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { Comment } from "@/lib/api/reader";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";

type Props = {
  storyId: number;
  chapterId: number;
  currentUserId: number | null;
  signedIn: boolean;
  loginHref: string;
};

/** The API's own page size; "Load more" grows the window instead of hiding the rest. */
const COMMENT_PAGE_SIZE = 50;

type CommentPage = { items: Comment[]; total: number | null };

/** Comments for one chapter: a flat thread with one reply level (memory-bank/reference/frontend.md). */
export function CommentSection({ storyId, chapterId, currentUserId, signedIn, loginHref }: Props) {
  const queryClient = useQueryClient();
  const { user } = useSession();
  const [limit, setLimit] = useState(COMMENT_PAGE_SIZE);
  const scope = ["comments", storyId, chapterId] as const;

  const comments = useQuery({
    queryKey: [...scope, limit] as const,
    // Keep the previous page on screen while "Load more" fetches the wider window: replacing the
    // thread with a skeleton on every page would make the reader lose their place.
    placeholderData: (previous) => previous,
    queryFn: async (): Promise<CommentPage> => {
      const { data, response } = await browserApi.GET(
        "/api/v1/stories/{story_id}/chapters/{chapter_id}/comments",
        {
          params: {
            path: { story_id: storyId, chapter_id: chapterId },
            query: { limit },
          },
        },
      );
      if (!response.ok) throw new Error(`comments answered ${response.status}`);
      // The total lives in the header, like every other list (ADR-138); an older API that sends
      // none keeps the list working with no counter and no "Load more".
      const declared = Number.parseInt(response.headers.get("x-total-count") ?? "", 10);
      return { items: data ?? [], total: Number.isFinite(declared) ? declared : null };
    },
  });

  const invalidate = () => queryClient.invalidateQueries({ queryKey: scope });

  function failed(response: Response, body: unknown) {
    const failure = mutationFailure(response, body);
    toast.error(failure.message);
  }

  const create = useMutation({
    mutationFn: async ({ content, parentId }: { content: string; parentId: number | null }) => {
      const { data, error, response } = await browserApi.POST(
        "/api/v1/stories/{story_id}/chapters/{chapter_id}/comments",
        {
          params: { path: { story_id: storyId, chapter_id: chapterId } },
          body: { content, parent_id: parentId },
        },
      );
      if (!data) {
        failed(response, error);
        return false;
      }
      await invalidate();
      return true;
    },
  });

  const update = useMutation({
    mutationFn: async ({ id, content }: { id: number; content: string }) => {
      const { data, error, response } = await browserApi.PATCH("/api/v1/comments/{comment_id}", {
        params: { path: { comment_id: id } },
        body: { content },
      });
      if (!data) {
        failed(response, error);
        return false;
      }
      await invalidate();
      return true;
    },
  });

  const remove = useMutation({
    mutationFn: async (id: number) => {
      const { error, response } = await browserApi.DELETE("/api/v1/comments/{comment_id}", {
        params: { path: { comment_id: id } },
      });
      if (!response.ok) {
        failed(response, error);
        return;
      }
      toast.success(t("comments.deleted"));
      // Drop the row (and its replies, which the API soft-deletes with it) from the cache first:
      // a refetch right after a soft delete can still come back with the old list, which would
      // make the comment flash onto the screen again.
      queryClient.setQueriesData<CommentPage>({ queryKey: scope }, (current) => {
        if (!current) return current;
        const items = current.items.filter((item) => item.id !== id && item.parent_id !== id);
        const removed = current.items.length - items.length;
        return {
          items,
          total: current.total === null ? null : Math.max(0, current.total - removed),
        };
      });
      await invalidate();
    },
  });

  const page = comments.data;
  const list = page?.items ?? [];
  // A reply whose root fell off the window must not vanish silently: it is drawn at top level.
  const roots = list.filter(
    (comment) =>
      comment.parent_id === null || !list.some((other) => other.id === comment.parent_id),
  );
  const repliesOf = (id: number) => list.filter((comment) => comment.parent_id === id);
  const total = page?.total ?? null;
  const hasMore = total !== null && list.length < total;
  const creatingRoot = create.isPending && create.variables?.parentId === null;
  const composerName = user?.display_name?.trim() || user?.username || null;

  const countLabel =
    total === null
      ? null
      : total === 1
        ? t("comments.countOne")
        : t("comments.count", { count: formatNumber(total) });

  const handlers = {
    currentUserId,
    pendingEditId: update.isPending ? (update.variables?.id ?? null) : null,
    pendingReplyId: create.isPending ? (create.variables?.parentId ?? null) : null,
    pendingDeleteId: remove.isPending ? (remove.variables ?? null) : null,
    onReply: (content: string, parentId: number) => create.mutateAsync({ content, parentId }),
    onEdit: (id: number, content: string) => update.mutateAsync({ id, content }),
    onDelete: (id: number) => remove.mutateAsync(id),
  };

  const loadFailed = (
    <Alert variant="destructive">
      <TriangleAlertIcon aria-hidden="true" />
      <AlertTitle>{t("comments.loadFailed")}</AlertTitle>
      <AlertDescription>
        <Button size="xs" variant="outline" onClick={() => void comments.refetch()}>
          {t("comments.retry")}
        </Button>
      </AlertDescription>
    </Alert>
  );

  return (
    <section aria-labelledby="comments-title">
      <SectionCard
        title={
          <span id="comments-title" className="flex items-center gap-2">
            <MessageSquareIcon aria-hidden="true" className="size-4 text-muted-foreground" />
            {t("comments.title")}
          </span>
        }
        description={t("comments.description")}
        action={countLabel ? <Badge variant="secondary">{countLabel}</Badge> : undefined}
        contentClassName="flex flex-col gap-4"
      >
        {signedIn ? (
          <div className="flex gap-3">
            {composerName ? (
              <AuthorAvatar name={composerName} size="sm" className="mt-0.5" />
            ) : null}
            <div className="min-w-0 flex-1">
              <CommentComposer
                submitLabel={t("comments.submit")}
                pending={creatingRoot}
                onSubmit={(content) => create.mutateAsync({ content, parentId: null })}
              />
            </div>
          </div>
        ) : (
          <div className="flex flex-col gap-3 rounded-lg border border-dashed border-border bg-muted/30 p-4 sm:flex-row sm:items-center sm:justify-between">
            <div className="flex flex-col gap-0.5">
              <p className="font-heading text-sm font-medium">{t("comments.guestTitle")}</p>
              <p className="text-sm text-muted-foreground">{t("comments.guestDescription")}</p>
            </div>
            <Button size="sm" render={<a href={loginHref} />}>
              {t("comments.signIn")}
            </Button>
          </div>
        )}

        {!page ? (
          comments.isError ? (
            loadFailed
          ) : (
            <ThreadSkeleton />
          )
        ) : roots.length === 0 ? (
          <EmptyState
            title={t("comments.emptyTitle")}
            description={t("comments.emptyDescription")}
          />
        ) : (
          <>
            {comments.isError ? loadFailed : null}

            <ul className="flex flex-col divide-y divide-border">
              {roots.map((root) => (
                <CommentItem
                  key={root.id}
                  comment={root}
                  replies={repliesOf(root.id)}
                  {...handlers}
                />
              ))}
            </ul>

            {hasMore ? (
              <div className="flex justify-center">
                <Button
                  variant="outline"
                  size="sm"
                  disabled={comments.isFetching}
                  onClick={() => setLimit((current) => current + COMMENT_PAGE_SIZE)}
                >
                  {comments.isFetching ? (
                    <Loader2Icon aria-hidden="true" className="animate-spin" />
                  ) : null}
                  {t("comments.loadMore")}
                </Button>
              </div>
            ) : null}
          </>
        )}
      </SectionCard>
    </section>
  );
}

/** Three comment-shaped rows, so the first paint promises the thread that is about to appear. */
function ThreadSkeleton() {
  return (
    <div className="flex flex-col gap-4" aria-hidden="true">
      {[0, 1, 2].map((row) => (
        <div key={row} className="flex gap-3">
          <Skeleton className="size-8 shrink-0 rounded-full" />
          <div className="flex min-w-0 flex-1 flex-col gap-2">
            <Skeleton className="h-3 w-36" />
            <Skeleton className="h-4 w-full" />
            <Skeleton className="h-4 w-2/3" />
          </div>
        </div>
      ))}
    </div>
  );
}
