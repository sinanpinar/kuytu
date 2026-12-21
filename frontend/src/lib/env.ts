import "server-only";

import { z } from "zod";

/**
 * Server-side environment. Everything the browser needs is either a `NEXT_PUBLIC_*` value
 * rendered into HTML on the server or comes through the BFF, so this module is server-only
 * and no other file may read `process.env` directly.
 *
 * Every value must be provided by `frontend/.env` for a host run, or by the Compose service
 * in containers; there are deliberately no hardcoded fallbacks.
 */
const flag = z
  .enum(["0", "1", "true", "false"])
  .optional()
  .transform((value) => value === "1" || value === "true");

/**
 * An optional, public configuration value that ends up in markup or a header.
 *
 * Three call sites share it: the two search-console tokens and the ad network's zone id. The
 * operator pastes each one into `.env`, so the value exists as soon as it is set. Empty means "not
 * configured yet" and every consumer omits what it would have produced rather than emitting an
 * empty attribute. These are public by definition — they appear in the HTML — so they are not
 * secrets, but only this module may read the environment.
 */
const optionalValue = z
  .string()
  .optional()
  .transform((value) => {
    const trimmed = value?.trim();
    return trimmed && trimmed.length > 0 ? trimmed : undefined;
  });

const envSchema = z.object({
  NODE_ENV: z.enum(["development", "test", "production"]),
  API_BASE_URL: z.string().url(),
  NEXT_PUBLIC_SITE_URL: z.string().url(),
  COOKIE_SECURE: z.boolean(),
  TRUST_UPSTREAM_PROXY: z.boolean(),
  /** Development-only: enables the mock checkout page and its signed webhook route. */
  DEV_PAYMENTS: z.boolean(),
  /** Must match the backend `WEBHOOK_SECRET`; only read by the dev webhook route. */
  WEBHOOK_SECRET: z.string().optional(),
  /** `<meta name="google-site-verification">` — Search Console. */
  GOOGLE_SITE_VERIFICATION: optionalValue,
  /** `<meta name="msvalidate.01">` — Bing Webmaster Tools. */
  BING_SITE_VERIFICATION: optionalValue,
  /**
   * Whether any third-party ad network is in use, which is the one thing the **content security
   * policy** still needs to know (ADR-129).
   *
   * Everything else about a slot — provider, zone, frame URL — lives in `ad_placements` and is
   * edited in Admin → Advertising, because the policy stopped naming a vendor in ADR-126: with
   * `frame-src 'self' https:` there is nothing vendor-specific left to read, so the request path
   * keeps no dependency on the database or on any particular network.
   *
   * `0` keeps `frame-src` out of the policy entirely (GUI `default-src 'self'`), so a deployment
   * that sells no network advertising is exactly as strict as it was before this integration.
   */
  AD_NETWORK: z.boolean(),
  /**
   * The publisher id `/ads.txt` authorizes (`exoclick.com, <id>, DIRECT`).
   *
   * Read at request time by the `ads.txt` route, never baked into a build: a wrong id authorizes a
   * stranger to sell our inventory, and an empty value therefore emits a comment-only file rather
   * than a record.
   */
  ADS_TXT_PUBLISHER_ID: optionalValue,
  /**
   * Whether the chapter reader may pin a 300×50 band to the bottom of a phone screen.
   *
   * Off unless the operator turns it on: a band that follows a reader down the page is the most
   * intrusive placement on the site, so it is an explicit opt-in rather than a default. The reader
   * reads it on the server and passes a boolean down; the band itself must not read the environment.
   */
  AD_STICKY: z.boolean(),
});

export type ServerEnv = z.infer<typeof envSchema>;

function readEnv(): ServerEnv {
  const nodeEnv = process.env.NODE_ENV ?? "production";
  const parsed = envSchema.safeParse({
    NODE_ENV: nodeEnv,
    API_BASE_URL: process.env.API_BASE_URL,
    NEXT_PUBLIC_SITE_URL: process.env.NEXT_PUBLIC_SITE_URL,
    COOKIE_SECURE: flag.parse(process.env.COOKIE_SECURE),
    TRUST_UPSTREAM_PROXY: flag.parse(process.env.TRUST_UPSTREAM_PROXY),
    DEV_PAYMENTS: flag.parse(process.env.DEV_PAYMENTS),
    WEBHOOK_SECRET: process.env.WEBHOOK_SECRET,
    GOOGLE_SITE_VERIFICATION: process.env.GOOGLE_SITE_VERIFICATION,
    BING_SITE_VERIFICATION: process.env.BING_SITE_VERIFICATION,
    AD_NETWORK: flag.parse(process.env.AD_NETWORK),
    ADS_TXT_PUBLISHER_ID: process.env.ADS_TXT_PUBLISHER_ID,
    AD_STICKY: flag.parse(process.env.NEXT_PUBLIC_AD_STICKY),
  });

  if (!parsed.success) {
    const keys = parsed.error.issues.map((issue) => issue.path.join(".")).join(", ");
    throw new Error(`Invalid server environment: ${keys}. See frontend/.env.example.`);
  }

  return parsed.data;
}

export const env: ServerEnv = readEnv();

/** Development-only screens (for example `/dev/ui`) are guarded with this flag. */
export const isDevelopment = env.NODE_ENV === "development";

/**
 * The mock checkout is only offered when the dev stack opts in explicitly. It is off in a
 * production build, and the route that posts the webhook refuses to run without the secret.
 */
export const mockPaymentsEnabled = env.DEV_PAYMENTS && Boolean(env.WEBHOOK_SECRET);
