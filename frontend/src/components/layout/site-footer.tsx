import Link from "next/link";
import { cacheLife } from "next/cache";

import { isDevelopment } from "@/lib/env";
import { t } from "@/lib/i18n";
import { LEGAL_PAGE_ORDER, LEGAL_PAGES } from "@/lib/legal/pages";

/** The two destinations that belong in a footer; the header owns the primary navigation. */
const discoverLinks = [
  { href: "/", label: "nav.home" },
  { href: "/stories", label: "nav.stories" },
] as const;

/**
 * The legal set, in the order it is published.
 *
 * These are the destinations the header does not carry and the ones a reader, a payment provider
 * or a regulator looks for at the bottom of the page, so they get their own labelled column.
 */
const legalLinks = LEGAL_PAGE_ORDER.map((id) => LEGAL_PAGES[id]);

/**
 * The site footer.
 *
 * Three blocks on a wide screen, one column on a phone: who this is (brand and tagline), where to
 * go (discovery, support), and a quiet bottom bar for the year. It reads as the end of the page
 * rather than a second menu — every link here is a destination the header does not carry (ADR-024).
 */
/**
 * The copyright year.
 *
 * `new Date()` during a prerender is an unstable value (Cache Components refuses it), so the year
 * is cached once instead: it only changes at new year, and `cacheLife("days")` keeps the footer
 * honest within a day of the rollover without making every page dynamic.
 */
async function copyrightYear(): Promise<number> {
  "use cache";
  cacheLife("days");
  return new Date().getFullYear();
}

export async function SiteFooter() {
  const year = await copyrightYear();

  return (
    <footer className="border-t border-border/80 bg-muted/20">
      <div className="mx-auto grid max-w-7xl gap-(--density-section) px-4 pt-10 pb-24 sm:px-6 md:grid-cols-2 md:pb-10 lg:grid-cols-[1.6fr_1fr_1fr] lg:px-8">
        <div className="flex flex-col gap-(--density-gap)">
          <Link href="/" className="flex w-fit items-center gap-(--density-gap) font-heading">
            <span
              aria-hidden="true"
              className="grid size-8 place-items-center rounded-full bg-primary text-xs font-bold text-primary-foreground"
            >
              K
            </span>
            <span className="text-base font-semibold tracking-tight">{t("app.name")}</span>
            <span className="sr-only">{t("shell.brandHome")}</span>
          </Link>
          <p className="max-w-sm text-sm leading-relaxed text-muted-foreground">
            {t("footer.tagline")}
          </p>
        </div>

        <nav aria-label={t("footer.discover")} className="flex flex-col gap-(--density-gap)">
          <h2 className="text-xs font-medium tracking-wide text-foreground uppercase">
            {t("footer.discover")}
          </h2>
          <ul className="flex flex-col gap-2">
            {discoverLinks.map((item) => (
              <li key={item.href}>
                <Link
                  href={item.href}
                  className="text-sm text-muted-foreground underline-offset-4 transition-colors hover:text-foreground hover:underline"
                >
                  {t(item.label)}
                </Link>
              </li>
            ))}
          </ul>
        </nav>

        <nav aria-label={t("footer.legal")} className="flex flex-col gap-(--density-gap)">
          <h2 className="text-xs font-medium tracking-wide text-foreground uppercase">
            {t("footer.legal")}
          </h2>
          <ul className="flex flex-col gap-2">
            {legalLinks.map((item) => (
              <li key={item.path}>
                <Link
                  href={item.path}
                  className="text-sm text-muted-foreground underline-offset-4 transition-colors hover:text-foreground hover:underline"
                >
                  {t(item.label)}
                </Link>
              </li>
            ))}
            <li>
              <Link
                href="/copyright"
                className="text-sm text-muted-foreground underline-offset-4 transition-colors hover:text-foreground hover:underline"
              >
                {t("footer.copyright")}
              </Link>
            </li>
          </ul>
        </nav>
      </div>

      <div className="border-t border-border/60">
        <div className="mx-auto flex max-w-7xl flex-col gap-2 px-4 py-5 text-xs text-muted-foreground sm:flex-row sm:items-center sm:justify-between sm:px-6 lg:px-8">
          <p>
            © {year} {t("app.name")}. {t("footer.rights")}
          </p>
          <p>{t("footer.madeBy")}</p>
          {isDevelopment ? (
            <Link href="/dev/ui" className="underline underline-offset-4 hover:text-foreground">
              {t("devUi.link")}
            </Link>
          ) : null}
        </div>
      </div>
    </footer>
  );
}
