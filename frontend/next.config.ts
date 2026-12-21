import type { NextConfig } from "next";

/**
 * Security headers for every response. CSP with the per-request nonce lives in `src/proxy.ts`;
 * HSTS is only sent when the deployment actually serves HTTPS (`COOKIE_SECURE=1`).
 */
const isHttpsDeployment = process.env.COOKIE_SECURE === "1";

const securityHeaders = [
  { key: "X-Content-Type-Options", value: "nosniff" },
  { key: "Referrer-Policy", value: "strict-origin-when-cross-origin" },
  { key: "X-Frame-Options", value: "DENY" },
  { key: "Permissions-Policy", value: "geolocation=(), microphone=(), camera=(), payment=()" },
  /**
   * `same-origin-allow-popups`, not `same-origin`.
   *
   * The stricter value severs the `opener` link on **every** window a page opens, which is not a
   * hypothetical: the ad network's click handler opens a named placeholder and then assigns its
   * `location.href`, so under `same-origin` the reference is dropped and the reader is left on a
   * blank tab while the click is still recorded. Measured 2026-12-01 with an A/B on one page and
   * three header variants: `same-origin` → blank tab, no header → target opens,
   * `same-origin-allow-popups` → target opens (ADR-127).
   *
   * What the stricter value would have bought is not being taken either way: `crossOriginIsolated`
   * also requires `Cross-Origin-Embedder-Policy`, which this site does not send, so the isolation
   * was never active — the cost was real and the benefit was not. `same-origin-allow-popups` keeps
   * the protection that matters (a page we did not open cannot reach back into this one) while
   * letting the popups we do open navigate. Nothing in this application opens a window itself;
   * the value exists for the frame in the ad slot.
   */
  { key: "Cross-Origin-Opener-Policy", value: "same-origin-allow-popups" },
  ...(isHttpsDeployment
    ? [{ key: "Strict-Transport-Security", value: "max-age=63072000; includeSubDomains; preload" }]
    : []),
];

const nextConfig: NextConfig = {
  // Docker images run the standalone server (`frontend/Dockerfile`); `next start` still works
  // locally, it just ignores the extra `.next/standalone` folder.
  output: "standalone",
  cacheComponents: true,
  partialPrefetching: true,
  turbopack: {
    rules: {
      "*.css": {
        loaders: ["@tailwindcss/turbopack"],
        as: "*.css",
      },
    },
  },
  async headers() {
    return [{ source: "/:path*", headers: securityHeaders }];
  },
  async redirects() {
    return [
      // The filtered catalogue used to live at /discover; keep old links and bookmarks working.
      // Query strings (filters, pagination) are carried over to the destination automatically.
      { source: "/discover", destination: "/stories", permanent: true },
      // Search moved onto the catalogue itself: /stories owns the box and the result list, so the
      // old route is a real redirect (307 — reversible) and `?q=` travels with it.
      { source: "/search", destination: "/stories", permanent: false },
    ];
  },
};

export default nextConfig;
