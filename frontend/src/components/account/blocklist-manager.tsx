"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState, type FormEvent } from "react";
import { toast } from "sonner";

import { AuthorAvatar } from "@/components/author/author-avatar";
import { EmptyState } from "@/components/feedback/empty-state";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { t } from "@/lib/i18n";
import { authorPath } from "@/lib/paths";

/** One blocked account, with the public profile the server resolved the id to (if any). */
export type BlockedUser = {
  id: number;
  username: string | null;
  displayName: string | null;
};

/**
 * Block/unblock by numeric user id; the list is whatever the server returns.
 *
 * The form submits on Enter as well as on the button, a row that is being unblocked does not
 * disable the whole list, and `router.refresh()` re-resolves the new row through the server so
 * a freshly blocked id turns into a name on the next render (ADR-139).
 */
export function BlocklistManager({ initial }: { initial: BlockedUser[] }) {
  const router = useRouter();
  const [added, setAdded] = useState<BlockedUser[]>([]);
  const [removed, setRemoved] = useState<number[]>([]);
  const [value, setValue] = useState("");
  const [pending, setPending] = useState(false);
  const [unblocking, setUnblocking] = useState<number | null>(null);

  // The server's list is the source of truth. These two short-lived overlays bridge the moment
  // between a successful write and `router.refresh()` answering with the resolved profile: a new
  // id appears at once, an unblocked row disappears at once, and once the refresh lands the
  // server list takes over (no effect, no state copied from props).
  const users = [
    ...initial.filter((user) => !removed.includes(user.id)),
    ...added.filter(
      (user) => !removed.includes(user.id) && !initial.some((item) => item.id === user.id),
    ),
  ];

  async function block(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const id = Number.parseInt(value, 10);
    if (!Number.isFinite(id) || id <= 0) {
      toast.error(t("blocked.invalidId"));
      return;
    }

    setPending(true);
    const { error, response } = await browserApi.POST("/api/v1/blocklist/{blocked_id}", {
      params: { path: { blocked_id: id } },
    });
    setPending(false);

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      return;
    }

    // The id is known before the profile is: show it at once, let the refresh fill in the name.
    setRemoved((current) => current.filter((item) => item !== id));
    setAdded((current) =>
      current.some((user) => user.id === id)
        ? current
        : [...current, { id, username: null, displayName: null }],
    );
    setValue("");
    toast.success(t("blocked.blockedNote"));
    router.refresh();
  }

  async function unblock(id: number) {
    setUnblocking(id);
    const { error, response } = await browserApi.DELETE("/api/v1/blocklist/{blocked_id}", {
      params: { path: { blocked_id: id } },
    });
    setUnblocking(null);

    if (!response.ok) {
      toast.error(mutationFailure(response, error).message);
      return;
    }

    setRemoved((current) => (current.includes(id) ? current : [...current, id]));
    router.refresh();
  }

  return (
    <div className="flex flex-col gap-(--density-stack)">
      <form onSubmit={(event) => void block(event)} className="flex flex-col gap-2">
        <div className="flex flex-wrap items-end gap-2">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="blocked-user-id">{t("blocked.userId")}</Label>
            <Input
              id="blocked-user-id"
              inputMode="numeric"
              value={value}
              onChange={(event) => setValue(event.target.value)}
              className="w-40"
              aria-describedby="blocked-user-id-hint"
            />
          </div>
          <Button type="submit" size="sm" disabled={pending}>
            {t("blocked.block")}
          </Button>
        </div>
        <p id="blocked-user-id-hint" className="text-xs text-muted-foreground">
          {t("blocked.userIdHint")}
        </p>
      </form>

      {users.length === 0 ? (
        <EmptyState title={t("blocked.emptyTitle")} description={t("blocked.emptyDescription")} />
      ) : (
        <ul className="divide-y divide-border overflow-hidden rounded-lg border border-border">
          {users.map((user) => {
            const name = user.displayName ?? user.username ?? t("blocked.deletedAccount");
            return (
              <li
                key={user.id}
                className="flex flex-wrap items-center justify-between gap-3 px-(--density-inset) py-(--density-gap)"
              >
                <span className="flex min-w-0 items-center gap-3">
                  <AuthorAvatar name={name} size="sm" />
                  <span className="flex min-w-0 flex-col">
                    {user.username ? (
                      <Link
                        href={authorPath(user.id, user.username)}
                        className="truncate text-sm font-medium hover:text-primary"
                      >
                        {name}
                      </Link>
                    ) : (
                      <span className="truncate text-sm font-medium text-muted-foreground">
                        {name}
                      </span>
                    )}
                    <span className="truncate text-xs text-muted-foreground">
                      {user.username ? `@${user.username} · ` : ""}
                      <span className="font-mono">#{user.id}</span>
                    </span>
                  </span>
                </span>
                <Button
                  size="xs"
                  variant="ghost"
                  disabled={unblocking !== null}
                  onClick={() => void unblock(user.id)}
                >
                  {unblocking === user.id ? t("blocked.unblocking") : t("blocked.unblock")}
                </Button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
