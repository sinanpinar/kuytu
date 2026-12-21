import { t } from "@/lib/i18n";
import type { LegalDocument } from "@/lib/legal/types";

/**
 * "On this page": an anchor list of the document's sections.
 *
 * It is a real `<nav>` with an accessible name, and every link points at a heading id the renderer
 * emits — a table of contents whose anchors do not resolve is worse than none, so both sides read
 * `section.id` from the same array.
 */
export function LegalToc({ document }: { document: LegalDocument }) {
  return (
    <nav aria-label={t("legal.onThisPage")} className="flex flex-col gap-2">
      <h2 className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
        {t("legal.onThisPage")}
      </h2>
      <ol className="flex flex-col gap-1.5 text-sm">
        {document.map((section) => (
          <li key={section.id}>
            <a
              href={`#${section.id}`}
              className="text-muted-foreground underline-offset-4 transition-colors hover:text-foreground hover:underline"
            >
              {section.heading}
            </a>
          </li>
        ))}
      </ol>
    </nav>
  );
}
