import type { Metadata } from "next";
import { headers } from "next/headers";
import type { ReactNode } from "react";

import { JsonLd } from "@/components/seo/json-ld";
import { fontVariables } from "@/app/fonts";
import { Toaster } from "@/components/feedback/toaster";
import { ThemeProvider } from "@/components/providers/theme-provider";
import { QueryProvider } from "@/components/providers/query-provider";
import { TooltipProvider } from "@/components/ui/tooltip";
import { parseAnalyticsHeader } from "@/lib/analytics/config";
import { env } from "@/lib/env";
import { t } from "@/lib/i18n";
import { themeClassName } from "@/lib/prefs";
import { readDensity, readTheme } from "@/lib/prefs.server";
import { DEFAULT_OG_IMAGE_PATH, OG_IMAGE_HEIGHT, OG_IMAGE_WIDTH, absoluteUrl } from "@/lib/seo";
import { cn } from "@/lib/utils";

import "./globals.css";

const title = `${t("app.name")} — ${t("app.tagline")}`;

/**
 * The site graph, emitted once for the whole site (`memory-bank/reference/frontend.md`).
 *
 * Two nodes, linked by `@id` rather than repeated inline: `WebSite` tells a crawler the site's
 * name and how to search it, `Organization` publishes who is behind it. Pages reference these ids
 * (`isPartOf`, `publisher`) instead of restating them, so a rename is one edit here.
 */
const siteJsonLd = {
  "@context": "https://schema.org",
  "@graph": [
    {
      "@type": "WebSite",
      "@id": `${env.NEXT_PUBLIC_SITE_URL}/#website`,
      name: t("app.name"),
      alternateName: t("app.tagline"),
      url: env.NEXT_PUBLIC_SITE_URL,
      inLanguage: "en",
      description: t("app.description"),
      publisher: { "@id": `${env.NEXT_PUBLIC_SITE_URL}/#organization` },
      potentialAction: {
        "@type": "SearchAction",
        target: `${env.NEXT_PUBLIC_SITE_URL}/stories?q={search_term_string}`,
        "query-input": "required name=search_term_string",
      },
    },
    {
      "@type": "Organization",
      "@id": `${env.NEXT_PUBLIC_SITE_URL}/#organization`,
      name: t("app.name"),
      url: env.NEXT_PUBLIC_SITE_URL,
      description: t("app.description"),
      /**
       * A publisher node without a logo is a node a knowledge panel cannot render. `/icon` is the
       * generated 512×512 brand mark (`app/icon.tsx`), so the URL is stable and needs no upload.
       */
      logo: {
        "@type": "ImageObject",
        url: absoluteUrl("/icon"),
        width: 512,
        height: 512,
      },
    },
  ],
};

/**
 * The root layout reads the theme and density cookies so the very first paint is already
 * correct, which makes every route render per request. That is deliberate (ADR-03/ADR-17):
 * HTML stays dynamic for cookies and for the nonce-based CSP (ADR-04).
 */
export const instant = false;

export const metadata: Metadata = {
  metadataBase: new URL(env.NEXT_PUBLIC_SITE_URL),
  title: { default: title, template: `%s — ${t("app.name")}` },
  description: t("app.description"),
  applicationName: t("app.name"),
  openGraph: {
    type: "website",
    locale: "en_US",
    siteName: t("app.name"),
    title,
    description: t("app.description"),
    url: "/",
    images: [
      {
        url: DEFAULT_OG_IMAGE_PATH,
        width: OG_IMAGE_WIDTH,
        height: OG_IMAGE_HEIGHT,
        alt: `${t("app.name")} — ${t("app.tagline")}`,
      },
    ],
  },
  twitter: {
    card: "summary_large_image",
    title,
    description: t("app.description"),
    images: [{ url: DEFAULT_OG_IMAGE_PATH, alt: `${t("app.name")} — ${t("app.tagline")}` }],
  },
  /**
   * Owner verification for the search consoles. Both tags are optional and come from `.env`
   * (`GOOGLE_SITE_VERIFICATION`, `BING_SITE_VERIFICATION`); an unset value omits its tag instead of
   * emitting an empty `content`, so the head never carries a broken verification line.
   */
  verification: {
    ...(env.GOOGLE_SITE_VERIFICATION ? { google: env.GOOGLE_SITE_VERIFICATION } : {}),
    ...(env.BING_SITE_VERIFICATION
      ? { other: { "msvalidate.01": env.BING_SITE_VERIFICATION } }
      : {}),
  },
};

/**
 * Root layout: document shell only.
 *
 * The visible chrome (header, footer, mobile tab bar) lives in `app/(site)/layout.tsx`, so the
 * auth routes — which stay in the root segment so the `@modal` interception keeps matching — get a
 * bare surface with nothing around the form (ADR-024).
 */
export default async function RootLayout({
  children,
  modal,
}: LayoutProps<"/"> & { modal: ReactNode }) {
  // Preferences come from cookies so the first paint already has the right theme and density.
  const [theme, density] = await Promise.all([readTheme(), readDensity()]);
  // The proxy generated a nonce for this request; next-themes injects an inline script that
  // needs it to pass the CSP.
  const requestHeaders = await headers();
  const nonce = requestHeaders.get("x-nonce") ?? undefined;
  // The proxy also resolved the tracker from the saved integration and put its script and
  // collection origins into the CSP. Rendering the tag from that same snapshot is what keeps the
  // two in step: the beacon host is `gateway.umami.is`, not the script host, and a tag built from
  // a literal used to post to an origin the policy did not allow (ADR-083).
  const analytics = parseAnalyticsHeader(requestHeaders.get("x-analytics-config"));

  return (
    <html
      lang="en"
      className={cn(fontVariables, themeClassName(theme))}
      data-density={density}
      suppressHydrationWarning
    >
      <body className="flex min-h-dvh flex-col">
        <JsonLd data={siteJsonLd} />
        <ThemeProvider defaultTheme={theme} nonce={nonce}>
          <QueryProvider>
            <TooltipProvider>
              {children}
              {/* Auth routes opened from the app render here as a dialog (ADR-022). */}
              {modal}
              <Toaster />
            </TooltipProvider>
          </QueryProvider>
        </ThemeProvider>
        {analytics.enabled ? (
          <script
            defer
            src={analytics.scriptUrl}
            data-website-id={analytics.websiteId}
            // Always written: the tracker's built-in default differs between the hosted and the
            // self-hosted build, and pinning it here is what makes the beacon deterministic.
            data-host-url={analytics.collectUrl}
            // `'strict-dynamic'` makes CSP3 browsers ignore host allowlists, so an external tag is
            // only allowed when it carries the request nonce (ADR-031).
            nonce={nonce}
          ></script>
        ) : null}
      </body>
    </html>
  );
}
