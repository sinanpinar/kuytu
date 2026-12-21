import type { MetadataRoute } from "next";

import { absoluteUrl } from "@/lib/seo";

/**
 * robots.txt: public discovery is indexable, every private or session-specific area is not.
 *
 * Two things this file deliberately does **not** do:
 *
 * - It does not list `/api`. That is the BFF (auth handlers and the proxy tunnel) and nothing
 *   there is a document, so a crawler that follows a `/api/proxy/...` link only spends budget on
 *   JSON — the rule stays.
 * - It does **not** block the reader route (`/story/{id}/{slug}/{order}`) any more (ADR-093).
 *   Disallowing a URL also hides its `noindex` from the crawler: the page would be reported as
 *   "blocked by robots.txt" and never receive the signal. The reader route now decides per
 *   chapter — a free chapter is `index, follow` because it is the only place the actual fiction
 *   text exists in HTML, and a locked chapter is `noindex, follow` so its links still flow. That
 *   decision has to be readable, which means the URL has to be crawlable.
 */
export default function robots(): MetadataRoute.Robots {
  return {
    rules: [
      {
        userAgent: "*",
        allow: "/",
        disallow: [
          "/api",
          "/account",
          "/wallet",
          "/subscription",
          "/orders",
          "/checkout",
          "/studio",
          "/moderation",
          "/admin",
          "/login",
          "/register",
          "/forgot-password",
          "/search",
          "/dev",
        ],
      },
    ],
    sitemap: absoluteUrl("/sitemap.xml"),
  };
}
