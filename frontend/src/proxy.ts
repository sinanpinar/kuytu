import { NextResponse } from "next/server";

import {
  ANALYTICS_DISABLED,
  analyticsOrigins,
  readAnalyticsConfig,
  serializeAnalyticsConfig,
} from "@/lib/analytics/config";
import { chapterExists, storyDocumentTarget, storyExists } from "@/lib/content/exists";
import { slugExists, taxonomyKind } from "@/lib/taxonomy/slugs";

/**
 * Request guard for the whole document surface.
 *
 * 1. Development-only routes (`/dev/*`) answer 404 in production. `notFound()` alone cannot do
 *    this: by then the shell has streamed and the status would still be 200 (ADR-18).
 * 2. Every page gets a fresh nonce-based CSP. The nonce also rides on the request headers so
 *    Next.js can attach it to its own scripts (ADR-04).
 */
const PRODUCTION_ONLY_PATHS = ["/dev"];

/**
 * Staff areas and the role level each one needs. The backend re-checks every action; this gate
 * exists so an unauthorised visitor gets a real `404` (streaming would otherwise answer 200
 * for a page that only renders the not-found UI) and never a half-rendered staff shell.
 */
const ROLE_GUARDS: ReadonlyArray<{ prefix: string; level: number }> = [
  { prefix: "/admin", level: 3 },
  { prefix: "/moderation", level: 2 },
];
const ROLE_LEVELS: Record<string, number> = { user: 0, author: 1, moderator: 2, admin: 3 };
const ACCESS_COOKIE = "kuytu_at";
const REFRESH_COOKIE = "kuytu_rt";
const REFRESH_COOKIE_PATH = "/";
const LEGACY_REFRESH_COOKIE_PATH = "/api";
const ACCESS_MAX_AGE_FALLBACK = 900;
const REFRESH_MAX_AGE_FALLBACK = 30 * 24 * 60 * 60;

function readCookie(cookieHeader: string, name: string): string | null {
  const entry = cookieHeader
    .split(";")
    .map((part) => part.trim())
    .find((part) => part.startsWith(`${name}=`));
  return entry ? entry.slice(name.length + 1) : null;
}

function withCookie(cookieHeader: string, name: string, value: string): string {
  const parts = cookieHeader
    .split(";")
    .map((part) => part.trim())
    .filter((part) => part.length > 0 && !part.startsWith(`${name}=`));
  parts.push(`${name}=${value}`);
  return parts.join("; ");
}

function decodeClaims(token: string | null): { role?: unknown; exp?: unknown } | null {
  if (!token) return null;
  const payload = token.split(".")[1];
  if (!payload) return null;
  try {
    return JSON.parse(Buffer.from(payload, "base64url").toString("utf8")) as {
      role?: unknown;
      exp?: unknown;
    };
  } catch {
    return null;
  }
}

function isAccessTokenExpired(token: string | null): boolean {
  const claims = decodeClaims(token);
  if (!claims || typeof claims.exp !== "number") return true;
  return claims.exp * 1000 <= Date.now();
}

/** Role claim of the access token. Decoded, never verified: this is a UX gate only. */
function roleFromCookieHeader(cookieHeader: string): string | null {
  const token = readCookie(cookieHeader, ACCESS_COOKIE);
  if (!token || isAccessTokenExpired(token)) return null;
  const claims = decodeClaims(token);
  return typeof claims?.role === "string" ? claims.role : null;
}

type RotatedSession = {
  accessToken: string;
  refreshToken: string;
  accessMaxAgeSeconds: number;
  refreshMaxAgeSeconds: number;
};

/**
 * Rotate the session from the refresh cookie before the page renders.
 *
 * The access cookie is expected to expire every 15 minutes, so a document request without it
 * must not be treated as signed out. Doing the rotation here (instead of in a server component)
 * keeps the status code and cookies correct even with PPR/streamed shells, and lets the guards
 * below see the new access token.
 */
async function rotateSession(refreshToken: string): Promise<RotatedSession | null> {
  const apiBaseUrl = process.env.API_BASE_URL;
  if (!apiBaseUrl) return null;
  try {
    const response = await fetch(`${apiBaseUrl}/api/v1/auth/refresh`, {
      method: "POST",
      headers: { "content-type": "application/json", accept: "application/json" },
      body: JSON.stringify({ refresh_token: refreshToken }),
      cache: "no-store",
    });
    if (!response.ok) return null;
    const data = (await response.json()) as {
      access_token?: unknown;
      refresh_token?: unknown;
      expires_in?: unknown;
      refresh_expires_in?: unknown;
    };
    const accessMaxAgeSeconds = Number(data.expires_in);
    const refreshMaxAgeSeconds = Number(data.refresh_expires_in);
    if (
      typeof data.access_token !== "string" ||
      typeof data.refresh_token !== "string" ||
      !Number.isFinite(accessMaxAgeSeconds) ||
      accessMaxAgeSeconds <= 0 ||
      !Number.isFinite(refreshMaxAgeSeconds) ||
      refreshMaxAgeSeconds <= 0
    ) {
      return null;
    }
    return {
      accessToken: data.access_token,
      refreshToken: data.refresh_token,
      accessMaxAgeSeconds,
      refreshMaxAgeSeconds,
    };
  } catch {
    return null;
  }
}

function setSessionCookies(response: NextResponse, session: RotatedSession): void {
  const secure = process.env.COOKIE_SECURE === "1";
  response.cookies.set({
    name: ACCESS_COOKIE,
    value: session.accessToken,
    httpOnly: true,
    sameSite: "lax",
    secure,
    path: "/",
    maxAge: session.accessMaxAgeSeconds || ACCESS_MAX_AGE_FALLBACK,
  });
  response.cookies.set({
    name: REFRESH_COOKIE,
    value: "",
    httpOnly: true,
    sameSite: "lax",
    secure,
    path: LEGACY_REFRESH_COOKIE_PATH,
    maxAge: 0,
  });
  response.cookies.set({
    name: REFRESH_COOKIE,
    value: session.refreshToken,
    httpOnly: true,
    sameSite: "lax",
    secure,
    path: REFRESH_COOKIE_PATH,
    maxAge: session.refreshMaxAgeSeconds || REFRESH_MAX_AGE_FALLBACK,
  });
}

function clearSessionCookies(response: NextResponse): void {
  const secure = process.env.COOKIE_SECURE === "1";
  response.cookies.set({
    name: ACCESS_COOKIE,
    value: "",
    httpOnly: true,
    sameSite: "lax",
    secure,
    path: "/",
    maxAge: 0,
  });
  response.cookies.set({
    name: REFRESH_COOKIE,
    value: "",
    httpOnly: true,
    sameSite: "lax",
    secure,
    path: LEGACY_REFRESH_COOKIE_PATH,
    maxAge: 0,
  });
  response.cookies.set({
    name: REFRESH_COOKIE,
    value: "",
    httpOnly: true,
    sameSite: "lax",
    secure,
    path: REFRESH_COOKIE_PATH,
    maxAge: 0,
  });
}

function isDevelopmentOnly(pathname: string): boolean {
  return PRODUCTION_ONLY_PATHS.some(
    (prefix) => pathname === prefix || pathname.startsWith(`${prefix}/`),
  );
}

type StaffGuard = (typeof ROLE_GUARDS)[number];

function staffGuardFor(pathname: string): StaffGuard | null {
  return (
    ROLE_GUARDS.find(
      (entry) => pathname === entry.prefix || pathname.startsWith(`${entry.prefix}/`),
    ) ?? null
  );
}

/** The staff surface: the pages that are measured by nobody. */
function isStaffPath(pathname: string): boolean {
  return staffGuardFor(pathname) !== null;
}

function roleLevel(role: string | null): number {
  return role ? (ROLE_LEVELS[role] ?? -1) : -1;
}

/**
 * Role as the database sees it, through the same endpoint the page guards use.
 *
 * `undefined` means "the API could not answer" (network error, 429, 5xx) — deliberately
 * different from `null` ("no session"): a rate-limited or briefly unavailable API must not
 * demote a moderator into a 404, so the caller falls back to the token claim.
 */
async function fetchRoleFromApi(accessToken: string): Promise<string | null | undefined> {
  const apiBaseUrl = process.env.API_BASE_URL;
  if (!apiBaseUrl) return undefined;
  try {
    const response = await fetch(`${apiBaseUrl}/api/v1/users/me`, {
      headers: { authorization: `Bearer ${accessToken}`, accept: "application/json" },
      cache: "no-store",
      signal: AbortSignal.timeout(3_000),
    });
    if (response.status === 401 || response.status === 403) return null;
    if (!response.ok) return undefined;
    const data = (await response.json()) as { role?: unknown };
    return typeof data.role === "string" ? data.role : undefined;
  } catch {
    return undefined;
  }
}

/**
 * Role of the current session for a staff-area decision.
 *
 * The access token's claim is the cheap answer, but it keeps the role from sign-in time until
 * the token is rotated: a user promoted to moderator/admin meanwhile already sees the menu
 * (`/auth/me` reads the database) and would get a 404 here. One `/users/me` call — staff paths
 * only — resolves the role from the database, which also makes a demotion immediate. When the
 * API cannot answer, the claim stays the fallback, so a transient failure never locks staff
 * out of their own area; the layout guard remains defence in depth.
 */
async function resolveStaffRole(cookieHeader: string): Promise<string | null> {
  const token = readCookie(cookieHeader, ACCESS_COOKIE);
  if (!token || isAccessTokenExpired(token)) return null;

  const role = await fetchRoleFromApi(token);
  // `null` = the API rejected the token: the session is gone, so there is no role to apply.
  if (role === null) return null;
  // `undefined` = the API could not answer: keep the claim rather than locking staff out.
  return role ?? roleFromCookieHeader(cookieHeader);
}

function notFoundResponse(): NextResponse {
  return new NextResponse(
    '<!doctype html><html lang="en"><head><meta charset="utf-8">' +
      '<meta name="robots" content="noindex, nofollow"><title>Not Found</title></head>' +
      "<body><p>404</p><h1>This page does not exist</h1>" +
      '<p><a href="/">Back to home</a></p></body></html>',
    {
      status: 404,
      headers: {
        "content-type": "text/html; charset=utf-8",
        "x-robots-tag": "noindex, nofollow",
      },
    },
  );
}

/**
 * Canonical story URL: `/story/{id}` has no slug segment.
 *
 * The slug is cosmetic and derived from the title (see `lib/paths.ts`), so the short form has
 * to resolve the story before it can redirect. Doing that here — instead of in the page — keeps
 * the answer a *real* `308`: a streamed Server Component can only emit a client-side redirect,
 * which tells a crawler nothing about the canonical URL.
 *
 * Only the id-only form pays for the lookup; `/story/{id}/{slug}` renders directly.
 */
const STORY_SHORT_PATH = /^\/story\/(\d+)\/?$/;

function slugifyTitle(value: string): string {
  const slug = value
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/(^-|-$)+/g, "")
    .slice(0, 60);
  return slug || "story";
}

async function canonicalStoryRedirect(pathname: string, url: URL): Promise<NextResponse | null> {
  const match = STORY_SHORT_PATH.exec(pathname);
  if (!match) return null;

  const apiBaseUrl = process.env.API_BASE_URL;
  if (!apiBaseUrl) return null;
  try {
    const response = await fetch(`${apiBaseUrl}/api/v1/stories/${match[1]}`, {
      headers: { accept: "application/json" },
      cache: "no-store",
      signal: AbortSignal.timeout(3_000),
    });
    // A 404 means the id does not resolve to a story: answer a real 404 here instead of letting
    // the streamed page render its not-found UI with a 200 (F-20). Other failures (5xx, network)
    // still fall through so a transient outage renders the normal error path.
    if (response.status === 404) return notFoundResponse();
    if (!response.ok) return null;
    const data = (await response.json()) as { title?: unknown };
    if (typeof data.title !== "string") return null;

    const target = new URL(
      `/story/${match[1]}/${slugifyTitle(data.title)}${url.search}`,
      url.origin,
    );
    return NextResponse.redirect(target, 308);
  } catch {
    // A transient API failure must not turn a page into an error: render it as before.
    return null;
  }
}

/**
 * The content security policy, built per request.
 *
 * The only third-party origins are the analytics ones, and they come from the API's saved
 * configuration rather than from a literal in this file: the tracker's script host and its
 * collection host are two *different* origins on Umami Cloud (`cloud.umami.is` serves the script,
 * `gateway.umami.is` receives the beacon), and hard-coding just the first one silently blocked
 * every pageview while the tag itself loaded fine (ADR-083). The same snapshot is attached to the
 * request headers so the tag in `layout.tsx` is rendered from exactly these origins.
 */
function buildCsp(
  nonce: string,
  isDev: boolean,
  analyticsOrigins: readonly string[],
  allowAdFrames: boolean,
): string {
  // Both directives need the same allowlist; one join keeps them from drifting.
  const thirdParty = analyticsOrigins.length > 0 ? ` ${analyticsOrigins.join(" ")}` : "";
  /**
   * `frame-src` names **no vendor** — only `https:` — and that is the point (ADR-126).
   *
   * An ad network serves its creatives from its own hosts *and* frames the advertiser's landing
   * page, so an allowlist written from one vendor's source is always one campaign short: the first
   * attempt named one host and a creative from a second was refused, the second named two and a
   * third-party landing domain was refused. Every added host taught the same lesson — the set is
   * unbounded and owned by somebody else.
   *
   * What actually contains an ad is the **frame**: a framed document cannot script this page, cannot
   * read its cookies, cannot submit its forms, and cannot navigate it. `script-src` keeps the nonce,
   * `frame-ancestors 'none'` keeps us un-frameable, `img-src`/`connect-src`/`object-src`/`base-uri`
   * stay exactly as strict. The one thing lost is "this page can only frame a list we wrote", and
   * the honest version of that guarantee was never about ad quality — the network's moderation
   * decides what a creative may show, not our policy.
   *
   * Still conditional: with no slot configured the directive is **absent**, and the policy falls
   * back to `default-src 'self'` — byte-for-byte a deployment without ads.
   */
  const frames = allowAdFrames ? " 'self' https:" : "";
  return [
    "default-src 'self'",
    `script-src 'self' 'nonce-${nonce}' 'strict-dynamic'${thirdParty}${isDev ? " 'unsafe-eval'" : ""}`,
    // Styles are the one relaxed directive: Sonner injects its stylesheet at runtime without a
    // nonce, and registry components set CSS variables through style attributes. Inline scripts
    // stay locked to the nonce (ADR-21).
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data: blob:",
    "font-src 'self'",
    `connect-src 'self'${thirdParty}${isDev ? " ws: wss:" : ""}`,
    ...(frames ? [`frame-src${frames}`] : []),
    "frame-ancestors 'none'",
    "base-uri 'self'",
    "form-action 'self'",
    "object-src 'none'",
  ].join("; ");
}

export async function proxy(request: Request) {
  // Proxy runs outside the app module graph, so it reads NODE_ENV directly instead of env.ts.
  const isDev = process.env.NODE_ENV !== "production";
  const url = new URL(request.url);
  const { pathname } = url;

  if (!isDev && isDevelopmentOnly(pathname)) {
    return notFoundResponse();
  }

  // `/story/{id}` → `/story/{id}/{slug}` as a real 308 (see `canonicalStoryRedirect`).
  const canonical = await canonicalStoryRedirect(pathname, url);
  if (canonical) return canonical;

  /**
   * A category or tag slug that does not exist is a **404**, not an empty page.
   *
   * The page itself cannot answer that: it resolves the slug while rendering, and partial
   * prerendering has already sent the shell, so `notFound()` produces a 200 with a not-found body
   * (F-20) — the soft 404 this check exists to prevent. `activeSlugs` fails open, so an unreachable
   * API leaves the request exactly as it was.
   */
  const taxonomy = taxonomyKind(pathname);
  if (taxonomy) {
    const exists = await slugExists(process.env.API_BASE_URL, taxonomy.kind, taxonomy.slug);
    // Only a definitive "no" becomes a 404; `null` (the API could not answer) renders as before.
    if (exists === false) return notFoundResponse();
  }

  /**
   * A story or chapter that does not exist is a **404**, not a page that renders the not-found UI
   * with a `200`.
   *
   * Same reason as the taxonomy check above, and the same mechanism: the page resolves its id while
   * rendering, so by the time it can call `notFound()` the shell has streamed and the status is
   * already `200` — `generateMetadata` cannot change it either, because it runs concurrently with
   * the shell (F-20, measured). `lib/content/exists` answers from an in-process cache and fails
   * open, so an unreachable API leaves the request exactly as it was.
   *
   * A chapter that exists but is **locked** is not touched: its page must keep answering `200` with
   * the paywall, which is why the check asks the chapter list rather than the chapter itself.
   */
  const target = storyDocumentTarget(pathname);
  if (target) {
    const apiBaseUrl = process.env.API_BASE_URL;
    // A segment that is not a positive integer names nothing the page could render.
    if (target.storyId === 0 || target.ordering === 0) return notFoundResponse();

    if (target.ordering === null) {
      const exists = await storyExists(apiBaseUrl, target.storyId);
      if (exists === false) return notFoundResponse();
    } else {
      const exists = await chapterExists(apiBaseUrl, target.storyId, target.ordering);
      if (exists === false) return notFoundResponse();
    }
  }

  let cookieHeader = request.headers.get("cookie") ?? "";
  const accessToken = readCookie(cookieHeader, ACCESS_COOKIE);
  const refreshToken = readCookie(cookieHeader, REFRESH_COOKIE);
  let rotated: RotatedSession | null = null;
  let clearSession = false;
  const isDocumentRequest =
    request.headers.get("rsc") === "1" ||
    (request.headers.get("accept") ?? "").includes("text/html");

  if (isDocumentRequest && isAccessTokenExpired(accessToken)) {
    if (refreshToken) {
      rotated = await rotateSession(refreshToken);
      if (rotated) {
        cookieHeader = withCookie(cookieHeader, ACCESS_COOKIE, rotated.accessToken);
        cookieHeader = withCookie(cookieHeader, REFRESH_COOKIE, rotated.refreshToken);
      } else {
        clearSession = true;
      }
    } else if (accessToken) {
      clearSession = true;
    }
  }

  // Staff areas answer 404 (not 403) so they never advertise themselves, and the status is
  // decided here because a streamed page cannot change it after the shell was sent. The role
  // is verified against the API (see `resolveStaffRole`): the claim alone keeps the role from
  // sign-in time, which made a freshly promoted user's menu entries answer 404.
  const staffGuard = staffGuardFor(pathname);
  if (staffGuard && roleLevel(await resolveStaffRole(cookieHeader)) < staffGuard.level) {
    return notFoundResponse();
  }

  const nonce = Buffer.from(crypto.randomUUID()).toString("base64");
  // Staff areas are not measured: an admin clicking through the panel would otherwise dominate
  // the numbers they are reading.
  const analytics = isStaffPath(pathname)
    ? ANALYTICS_DISABLED
    : await readAnalyticsConfig(process.env.API_BASE_URL);
  // Staff areas carry no ads either: the panel is not a place a reader spends time, and a slot is a
  // property of the reader surface.
  const allowAdFrames = !isStaffPath(pathname) && process.env.AD_NETWORK === "1";
  const csp = buildCsp(nonce, isDev, analyticsOrigins(analytics), allowAdFrames);

  const requestHeaders = new Headers(request.headers);
  if (cookieHeader !== (request.headers.get("cookie") ?? "")) {
    requestHeaders.set("cookie", cookieHeader);
  }
  requestHeaders.set("x-nonce", nonce);
  requestHeaders.set("content-security-policy", csp);
  // The tag in `app/layout.tsx` is rendered from this snapshot, so the script it loads and the
  // origin the policy above allows are always the same pair.
  if (analytics.enabled) {
    requestHeaders.set("x-analytics-config", serializeAnalyticsConfig(analytics));
  } else {
    requestHeaders.delete("x-analytics-config");
  }

  const response = NextResponse.next({ request: { headers: requestHeaders } });
  if (rotated) setSessionCookies(response, rotated);
  else if (clearSession) clearSessionCookies(response);
  response.headers.set("content-security-policy", csp);
  return response;
}

export const config = {
  // Documents only: API routes carry their own headers, and every `/_next/*` asset (including
  // the dev HMR socket) must reach the framework untouched.
  matcher: ["/((?!api|_next|favicon.ico).*)"],
};
