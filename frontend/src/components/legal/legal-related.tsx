import Link from "next/link";

import { t } from "@/lib/i18n";
import type { LegalPage } from "@/lib/legal/pages";

/**
 * The other documents.
 *
 * Legal pages are read in pairs — someone on the refund page usually wants the terms — so each
 * page carries the same compact list instead of the reader going back to the footer.
 */
export function LegalRelated({ pages }: { pages: readonly LegalPage[] }) {
  return (
    <nav aria-label={t("legal.related")} className="flex flex-col gap-2">
      <h2 className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
        {t("legal.related")}
      </h2>
      <ul className="flex flex-col gap-1.5 text-sm">
        {pages.map((page) => (
          <li key={page.id}>
            <Link
              href={page.path}
              className="text-muted-foreground underline-offset-4 transition-colors hover:text-foreground hover:underline"
            >
              {t(page.label)}
            </Link>
          </li>
        ))}
      </ul>
    </nav>
  );
}
