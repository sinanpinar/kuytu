/**
 * The Umami tracker configuration, read from the API and used by **two** consumers that must
 * never disagree:
 *
 * - `src/proxy.ts` builds the content security policy from it (`script-src` for the tracker,
 *   `connect-src` for the beacon);
 * - `src/app/layout.tsx` renders the tag itself from the same snapshot, carried on a request
 *   header so the two cannot drift within one request.
 *
 * This module is deliberately runtime-agnostic: the proxy and a Server Component both import it,
 * so no `server-only` marker and no Node API.
 *
 * The endpoint answers `enabled: false` (every other field null) when the integration is off or
 * half-configured. That is not an error case; it is the state the site ships in until an operator
 * saves a website id.
 */

/** What the API answers, before validation. */
type RawAnalyticsConfig = {
  enabled?: unknown;
  script_url?: unknown;
  collect_url?: unknown;
  website_id?: unknown;
};

/** A validated tracker configuration, or the explicit disabled marker. */
export type AnalyticsConfig =
  { enabled: false } | { enabled: true; scriptUrl: string; collectUrl: string; websiteId: string };

export const ANALYTICS_DISABLED: AnalyticsConfig = { enabled: false };

/** How long the proxy reuses one answer. A saved change takes effect within this window. */
export const ANALYTICS_CACHE_MS = 30_000;

/** The proxy may not delay a document for analytics. */
const ANALYTICS_TIMEOUT_MS = 2_000;

/** Only absolute `http(s)` URLs reach the CSP, so a bad value cannot widen it. */
function httpUrl(value: unknown): string | null {
  if (typeof value !== "string") return null;
  try {
    const url = new URL(value);
    if (url.protocol !== "http:" && url.protocol !== "https:") return null;
    return url.toString().replace(/\/$/, "");
  } catch {
    return null;
  }
}

/** Validate one answer; anything incomplete degrades to "disabled" instead of half-working. */
export function parseAnalyticsConfig(raw: unknown): AnalyticsConfig {
  const value = (raw ?? {}) as RawAnalyticsConfig;
  if (value.enabled !== true) return ANALYTICS_DISABLED;

  const scriptUrl = httpUrl(value.script_url);
  const collectUrl = httpUrl(value.collect_url);
  const websiteId = typeof value.website_id === "string" ? value.website_id.trim() : "";
  if (!scriptUrl || !collectUrl || websiteId === "") return ANALYTICS_DISABLED;

  return { enabled: true, scriptUrl, collectUrl, websiteId };
}

/** Read the snapshot the proxy attached to the request; absent or broken means disabled. */
export function parseAnalyticsHeader(value: string | null): AnalyticsConfig {
  if (!value) return ANALYTICS_DISABLED;
  try {
    return parseAnalyticsConfig(JSON.parse(value));
  } catch {
    return ANALYTICS_DISABLED;
  }
}

/**
 * The request header form of a config.
 *
 * It uses the **API's** key names, not the camelCase ones this module prefers, so exactly one
 * schema crosses the proxy → layout boundary. An earlier version serialised the parsed object and
 * the layout read `script_url` off camelCase fields, which silently produced "disabled": the policy
 * had the origins and the tag was missing.
 */
export function serializeAnalyticsConfig(config: AnalyticsConfig): string {
  if (!config.enabled) return JSON.stringify({ enabled: false });
  return JSON.stringify({
    enabled: true,
    script_url: config.scriptUrl,
    collect_url: config.collectUrl,
    website_id: config.websiteId,
  });
}

/** The origins the content security policy has to allow, deduplicated. */
export function analyticsOrigins(config: AnalyticsConfig): string[] {
  if (!config.enabled) return [];
  const origins = [new URL(config.scriptUrl).origin, new URL(config.collectUrl).origin];
  return [...new Set(origins)];
}

let cached: { at: number; config: AnalyticsConfig } | null = null;

/**
 * Read the configuration, at most once per [`ANALYTICS_CACHE_MS`].
 *
 * A failure never fails the page: the last good answer is reused, and when there is none the tag
 * stays off. Analytics is the one subsystem whose outage must be invisible to a reader.
 */
export async function readAnalyticsConfig(
  apiBaseUrl: string | undefined,
): Promise<AnalyticsConfig> {
  const now = Date.now();
  if (cached && now - cached.at < ANALYTICS_CACHE_MS) return cached.config;
  if (!apiBaseUrl) return ANALYTICS_DISABLED;

  try {
    const response = await fetch(`${apiBaseUrl}/api/v1/analytics/config`, {
      headers: { accept: "application/json" },
      cache: "no-store",
      signal: AbortSignal.timeout(ANALYTICS_TIMEOUT_MS),
    });
    if (!response.ok) throw new Error(`analytics config answered ${response.status}`);
    const config = parseAnalyticsConfig(await response.json());
    cached = { at: now, config };
    return config;
  } catch {
    // Cache the fallback too: an unreachable API must not cost every document two seconds.
    cached = { at: now, config: cached?.config ?? ANALYTICS_DISABLED };
    return cached.config;
  }
}
