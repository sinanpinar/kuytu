import { MobileTabBar } from "@/components/layout/mobile-tab-bar";
import { SiteFooter } from "@/components/layout/site-footer";
import { SiteHeader } from "@/components/layout/site-header";
import { t } from "@/lib/i18n";

/**
 * The public and authenticated chrome.
 *
 * Everything with a header and a footer lives under `app/(site)`. The auth routes stay outside this
 * group on purpose: `/login`, `/register` and `/forgot-password` are the only screens that are the
 * whole page, so a visitor typing a code is not distracted by navigation (ADR-024).
 */
export default function SiteLayout({ children }: LayoutProps<"/">) {
  return (
    <>
      <a
        href="#main-content"
        className="sr-only rounded-md bg-primary px-3 py-2 text-primary-foreground focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-50"
      >
        {t("shell.skipToContent")}
      </a>
      <SiteHeader />
      <main id="main-content" className="flex-1 pb-24 md:pb-0">
        {children}
      </main>
      <SiteFooter />
      <MobileTabBar />
    </>
  );
}
