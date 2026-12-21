import { formatCalendarDate } from "@/lib/format";
import { t } from "@/lib/i18n";
import { LEGAL_DOCUMENTS } from "@/lib/legal/config";

/**
 * Version and dates for the document set.
 *
 * The values are literals from `lib/legal/config.ts`, never `new Date()`: a legal page has to show
 * the version that was published, and a clock read inside a render is both unstable for Cache
 * Components and wrong the moment the deployment timezone differs from the reader's.
 *
 * The label and the value share one element on purpose. A `<dl>` of `<dt>`/`<dd>` pairs reads as
 * "Version1.0.0" to anything that extracts text — a screen reader, a crawler, a diff — and the
 * sentence a reader needs is "Version 1.0.0".
 */
export function LegalMeta() {
  return (
    <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground">
      <span className="text-foreground">
        {t("legal.version")} {LEGAL_DOCUMENTS.version}
      </span>
      <span aria-hidden="true">·</span>
      <span>
        {t("legal.effective")}{" "}
        <time dateTime={LEGAL_DOCUMENTS.effective}>
          {formatCalendarDate(LEGAL_DOCUMENTS.effective)}
        </time>
      </span>
      <span aria-hidden="true">·</span>
      <span>
        {t("legal.lastUpdated")}{" "}
        <time dateTime={LEGAL_DOCUMENTS.updated}>
          {formatCalendarDate(LEGAL_DOCUMENTS.updated)}
        </time>
      </span>
    </p>
  );
}
