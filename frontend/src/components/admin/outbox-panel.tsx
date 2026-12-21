"use client";

import type { ColumnDef } from "@tanstack/react-table";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/admin/data-table";
import { Button } from "@/components/ui/button";
import type { OutboxEvent } from "@/lib/api/admin";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import { formatDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/** One counter in the health strip: a link, because a number an operator cannot click is a dead end. */
export type OutboxStatusLink = {
  key: string;
  href: string;
  label: string;
  count: number;
  /** A second, muted number (the all-time total behind a windowed counter). */
  hint?: string;
  active: boolean;
  tone?: "danger";
};

export type OutboxPagination = {
  from: number;
  to: number;
  total: number;
  prevHref: string | null;
  nextHref: string | null;
};

type Props = {
  events: OutboxEvent[];
  links: OutboxStatusLink[];
  pagination: OutboxPagination;
  oldestPendingAt: string | null;
  filtered: boolean;
};

const STATUS_TONE: Record<string, string> = {
  delivered: "border-emerald-500/40 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400",
  pending: "border-border bg-muted/40 text-muted-foreground",
  processing: "border-sky-500/40 bg-sky-500/10 text-sky-600 dark:text-sky-400",
  failed: "border-amber-500/40 bg-amber-500/10 text-amber-600 dark:text-amber-400",
  dead: "border-destructive/50 bg-destructive/10 text-destructive",
};

/**
 * The outbox table: counters that filter, one page of rows, and the one action that changes state
 * (requeue) on the rows that can take it.
 *
 * The filters themselves are a plain server-rendered form in the page, so a filtered view is a URL
 * an operator can bookmark — and it works before hydration.
 */
export function OutboxPanel({ events, links, pagination, oldestPendingAt, filtered }: Props) {
  const router = useRouter();
  const [pending, setPending] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);

  async function requeue(eventId: string) {
    setPending(eventId);
    const result = await browserApi.POST("/api/v1/admin/outbox/{event_id}/requeue", {
      params: { path: { event_id: eventId } },
    });
    setPending(null);
    if (!result.response.ok) {
      toast.error(mutationFailure(result.response, result.error).message);
      return;
    }
    toast.success(t("admin.requeued"));
    router.refresh();
  }

  async function copyId(eventId: string) {
    try {
      await navigator.clipboard.writeText(eventId);
      setCopied(eventId);
      toast.success(t("admin.outboxCopied"));
    } catch {
      toast.error(t("admin.outboxCopyFailed"));
    }
  }

  function rowActions(event: OutboxEvent) {
    return (
      <div className="flex flex-wrap items-center gap-1">
        <Button size="sm" variant="ghost" onClick={() => void copyId(event.id)}>
          {copied === event.id ? t("admin.outboxCopiedShort") : t("admin.outboxCopyId")}
        </Button>
        {event.status === "failed" || event.status === "dead" || event.status === "processing" ? (
          <Button
            size="sm"
            variant="outline"
            disabled={pending !== null}
            onClick={() => void requeue(event.id)}
          >
            {t("admin.requeue")}
          </Button>
        ) : null}
      </div>
    );
  }

  const columns: ColumnDef<OutboxEvent, unknown>[] = [
    {
      id: "type",
      header: t("admin.outboxColumnType"),
      cell: ({ row }) => <span className="font-mono text-xs">{row.original.type}</span>,
    },
    {
      id: "target",
      header: t("admin.outboxColumnTarget"),
      cell: ({ row }) => <TargetValue target={row.original.target} />,
    },
    {
      id: "status",
      header: t("admin.outboxColumnStatus"),
      cell: ({ row }) => <StatusPill status={row.original.status} />,
    },
    {
      id: "attempts",
      header: t("admin.outboxColumnAttempts"),
      cell: ({ row }) => (
        <span className="tabular-nums text-muted-foreground">{row.original.attempts}</span>
      ),
    },
    {
      id: "created",
      header: t("admin.outboxColumnCreated"),
      cell: ({ row }) => (
        <span className="whitespace-nowrap text-muted-foreground">
          {formatDate(row.original.created_at)}
        </span>
      ),
    },
    {
      id: "next",
      header: t("admin.outboxColumnNextAttempt"),
      cell: ({ row }) => (
        <span className="whitespace-nowrap text-muted-foreground">
          {row.original.status === "delivered" ? "—" : formatDate(row.original.next_attempt_at)}
        </span>
      ),
    },
    {
      id: "error",
      header: t("admin.outboxColumnError"),
      cell: ({ row }) => <ErrorCell event={row.original} />,
    },
    {
      id: "actions",
      header: "",
      cell: ({ row }) => rowActions(row.original),
    },
  ];

  return (
    <section className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 className="font-heading text-lg font-medium">{t("admin.outboxTitle")}</h2>
        {oldestPendingAt ? (
          <span className="text-xs text-muted-foreground">
            {t("admin.outboxOldest")}: {formatDate(oldestPendingAt)}
          </span>
        ) : null}
      </div>
      <p className="text-sm text-muted-foreground">{t("admin.outboxDescription")}</p>

      <div className="flex flex-wrap gap-2 text-xs">
        {links.map((link) => (
          <Link
            key={link.key}
            href={link.href}
            aria-current={link.active ? "true" : undefined}
            className={cn(
              "flex items-center gap-2 rounded-full border px-3 py-1 transition-colors",
              link.tone === "danger"
                ? "border-destructive/50 text-destructive"
                : "border-border text-muted-foreground",
              link.active
                ? "bg-foreground/10 font-medium text-foreground"
                : "hover:bg-muted/60 hover:text-foreground",
            )}
          >
            <span>{link.label}</span>
            <span className="font-mono tabular-nums">{link.count}</span>
            {link.hint ? <span className="opacity-70">{link.hint}</span> : null}
          </Link>
        ))}
        {filtered ? (
          <Link
            href="/admin/automation"
            className="rounded-full border border-dashed border-border px-3 py-1 text-muted-foreground hover:text-foreground"
          >
            {t("admin.outboxFilterClear")}
          </Link>
        ) : null}
      </div>

      <DataTable
        data={events}
        columns={columns}
        label={t("admin.outboxTableLabel")}
        emptyMessage={filtered ? t("admin.outboxEmptyFiltered") : t("admin.outboxEmpty")}
        renderCard={(event) => (
          <div className="flex flex-col gap-2 text-xs">
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-mono">{event.type}</span>
              <StatusPill status={event.status} />
              <span className="text-muted-foreground">
                {t("admin.outboxAttempts")}: {event.attempts}
              </span>
            </div>
            <TargetValue target={event.target} />
            <span className="text-muted-foreground">{formatDate(event.created_at)}</span>
            <ErrorCell event={event} />
            {rowActions(event)}
          </div>
        )}
      />

      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
        <span className="tabular-nums">
          {pagination.total === 0
            ? t("admin.outboxShowingNone")
            : t("admin.outboxShowing")
                .replace("{from}", String(pagination.from))
                .replace("{to}", String(pagination.to))
                .replace("{total}", String(pagination.total))}
        </span>
        <div className="flex gap-2">
          <PageLink href={pagination.prevHref} label={t("admin.outboxPrevious")} />
          <PageLink href={pagination.nextHref} label={t("admin.outboxNext")} />
        </div>
      </div>
    </section>
  );
}

function PageLink({ href, label }: { href: string | null; label: string }) {
  if (href === null) {
    return <span className="rounded-lg border border-border/50 px-3 py-1 opacity-50">{label}</span>;
  }
  return (
    <Link href={href} className="rounded-lg border border-border px-3 py-1 hover:text-foreground">
      {label}
    </Link>
  );
}

function StatusPill({ status }: { status: string }) {
  return (
    <span
      className={cn(
        "rounded-full border px-2 py-0.5 text-xs font-medium",
        STATUS_TONE[status] ?? "border-border text-muted-foreground",
      )}
    >
      {status}
    </span>
  );
}

/** `{ story_id: 12 }` reads as `story #12`; nothing else about the payload is shown. */
function TargetValue({ target }: { target: Record<string, unknown> }) {
  const [key, value] = Object.entries(target)[0] ?? [];
  if (key === undefined) return <span className="text-muted-foreground">—</span>;
  const name = key.replace(/_id$/, "");
  return (
    <span className="font-mono text-xs">
      {name} <span className="text-muted-foreground">#{String(value)}</span>
    </span>
  );
}

/**
 * The error line, truncated to a readable width and expandable: the delivery error is the one
 * thing an operator opens this page for, and `last_error` can be a thousand characters.
 */
function ErrorCell({ event }: { event: OutboxEvent }) {
  const [open, setOpen] = useState(false);
  if (!event.last_error) return <span className="text-muted-foreground">—</span>;
  const long = event.last_error.length > 80;
  return (
    <div className="flex max-w-md flex-col gap-1">
      <span
        className={cn("text-destructive", open ? "break-words whitespace-pre-wrap" : "truncate")}
        title={event.last_error}
      >
        {event.last_error}
      </span>
      {long ? (
        <button
          type="button"
          className="self-start text-xs text-muted-foreground underline-offset-2 hover:underline"
          onClick={() => setOpen((value) => !value)}
        >
          {open ? t("admin.outboxErrorLess") : t("admin.outboxErrorMore")}
        </button>
      ) : null}
    </div>
  );
}
