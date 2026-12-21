import { StatusBadge } from "@/components/ui/status-badge";
import type { CaseNote } from "@/lib/api/moderation";
import { formatDate, formatDateTime } from "@/lib/format";
import { t } from "@/lib/i18n";
import { NOTE_KIND } from "@/lib/status";

/**
 * Case notes: a moderator's note or an automation sanction proposal.
 *
 * The note kind goes through its map and the author is named by what the row actually holds — a
 * user id, a service account, or the automation — instead of whichever id happened to be first.
 */
export function NotesFeed({ notes }: { notes: CaseNote[] }) {
  if (notes.length === 0) {
    return <p className="text-sm text-muted-foreground">{t("moderation.notesEmpty")}</p>;
  }

  return (
    <ul className="flex flex-col gap-2">
      {notes.map((note) => (
        <li
          key={note.id}
          className="flex flex-col gap-1.5 rounded-lg border border-border bg-muted/30 p-2.5 text-sm"
        >
          <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
            <StatusBadge value={note.kind} map={NOTE_KIND} />
            <span>{authorLabel(note)}</span>
            <time
              dateTime={note.created_at}
              title={formatDateTime(note.created_at)}
              className="ml-auto"
            >
              {formatDate(note.created_at)}
            </time>
          </div>
          <p className="whitespace-pre-line">{note.body}</p>
        </li>
      ))}
    </ul>
  );
}

function authorLabel(note: CaseNote): string {
  if (note.author_user_id) return `#${note.author_user_id}`;
  if (note.service_account_id) {
    return `${t("moderation.serviceAccount")} #${note.service_account_id}`;
  }
  return t("moderation.automation");
}
