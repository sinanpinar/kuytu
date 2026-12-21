import "server-only";

import createClient from "openapi-fetch";
import { headers } from "next/headers";

import type { paths } from "@/lib/api/types";
import { env } from "@/lib/env";
import { resolveClientIp } from "@/lib/http/client-ip";

/**
 * Server-side API clients.
 *
 * Two of them, because the rate-limit header and the `"use cache"` directive are incompatible:
 * reading `headers()` inside a cached function counts as a runtime-API access and makes Next skip
 * the cache entry entirely (measured: three views of `/stories` sent three API requests instead of
 * one). So the split is by call site, not by taste:
 *
 * - `cachedServerApi` — for `"use cache"` reads. The data is identical for every visitor (published
 *   lists, the taxonomy, plans), so a per-client rate-limit bucket buys nothing; the call only
 *   happens on a cache miss.
 * - `serverApi` — for uncached reads. These run once per view (`getStory`, `getChapters`, `getAd`,
 *   the admin pages) and are exactly what the single-shared-bucket problem hit, so they forward the
 *   real client address.
 *
 * Caching itself lives in `catalog.ts` / `money.ts` through `"use cache"`, never here.
 */
export const cachedServerApi = createClient<paths>({
  baseUrl: env.API_BASE_URL,
  headers: { accept: "application/json" },
});

export const serverApi = createClient<paths>({
  baseUrl: env.API_BASE_URL,
  headers: { accept: "application/json" },
});

/**
 * Forward the real client address on every uncached server-side call.
 *
 * The backend rate-limits per client (60/min by default). Without this, every document a Server
 * Component renders would reach the API from the web container's own address and share a single
 * bucket for **all** visitors — one busy page and honest readers start seeing 429s (the story
 * detail, chapters and ads are uncached, so they hit the API on every view). The BFF does the same
 * through `buildUpstreamHeaders`; this closes the gap for direct Server Component calls.
 *
 * Only used when a proxy we control sits in front (`TRUST_UPSTREAM_PROXY`), and the **last**
 * `X-Forwarded-For` hop is taken — the one our proxy appended — so a client cannot forge a fresh
 * bucket. This middleware is deliberately attached to `serverApi` alone: `cachedServerApi` must not
 * touch `headers()`, or the `"use cache"` entries stop being written.
 */
serverApi.use({
  async onRequest({ request }) {
    if (!env.TRUST_UPSTREAM_PROXY) return request;
    try {
      const incoming = await headers();
      const clientIp = resolveClientIp({
        forwardedFor: incoming.get("x-forwarded-for"),
        realIp: incoming.get("x-real-ip"),
        trustUpstreamProxy: true,
      });
      if (clientIp) request.headers.set("x-forwarded-for", clientIp);
    } catch {
      // No request context (a cache scope slipped through): keep the call as-is.
    }
    return request;
  },
});
