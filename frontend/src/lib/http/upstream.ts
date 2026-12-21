import { NextResponse } from "next/server";

import { env, isDevelopment } from "@/lib/env";
import { localizeErrorPayload } from "@/lib/errors";
import { buildUpstreamHeaders, isValidRequestId, resolveClientIp } from "@/lib/http/client-ip";
import { parseJson } from "@/lib/http/request-body";

type RequestLike = {
  headers: { get(name: string): string | null };
};

export type UpstreamResult = {
  status: number;
  headers: Headers;
  body: string;
};

/** Frontend-to-backend timeout; a hanging upstream must not hold the request forever. */
const UPSTREAM_TIMEOUT_MS = 10_000;

/** Room for the proxy and the client IP helpers: both need the same three headers. */
export function requestIdFrom(request: RequestLike): string {
  const incoming = request.headers.get("x-request-id");
  return isValidRequestId(incoming) ? incoming : crypto.randomUUID();
}

export function clientIpFrom(request: RequestLike): string | null {
  return resolveClientIp({
    forwardedFor: request.headers.get("x-forwarded-for"),
    realIp: request.headers.get("x-real-ip"),
    trustUpstreamProxy: env.TRUST_UPSTREAM_PROXY,
  });
}

type CallInput = {
  path: string;
  method: string;
  accessToken?: string | null;
  request: RequestLike;
  body?: string;
  contentType?: string;
};

/** One upstream call with the BFF header rules applied. Throws on network failure. */
export async function callUpstream({
  path,
  method,
  accessToken,
  request,
  body,
  contentType,
}: CallInput): Promise<UpstreamResult> {
  const response = await fetch(`${env.API_BASE_URL}${path}`, {
    method,
    headers: buildUpstreamHeaders({
      accessToken,
      clientIp: clientIpFrom(request),
      requestId: requestIdFrom(request),
      contentType,
    }),
    body,
    cache: "no-store",
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
  });

  return {
    status: response.status,
    headers: response.headers,
    body: response.status === 204 || response.status === 304 ? "" : await response.text(),
  };
}

const PASS_THROUGH_HEADERS = [
  "content-type",
  // A download is only usable with its filename: the account export sets `attachment; filename=…`
  // and the browser falls back to the URL's last segment without this header (ADR-030).
  "content-disposition",
  "retry-after",
  // A list's total travels in this header (ADR-114/ADR-138). The comment thread is read in the
  // browser, not on the server, so without this the page can neither print "N comments" nor
  // offer "Load more" — the count would stop at the tunnel (ADR-138).
  "x-total-count",
  "x-ratelimit-limit",
  "x-ratelimit-remaining",
  "x-ratelimit-reset",
  "x-request-id",
];

/** Streams an upstream response back with only the headers the browser needs. */
export function passThrough(upstream: UpstreamResult): NextResponse {
  const headers = new Headers();
  for (const name of PASS_THROUGH_HEADERS) {
    const value = upstream.headers.get(name);
    if (value) headers.set(name, value);
  }

  const hasBody = upstream.status !== 204 && upstream.status !== 304 && upstream.body.length > 0;
  return new NextResponse(hasBody ? upstream.body : null, { status: upstream.status, headers });
}

/**
 * Relays a backend error with our English copy so the browser never receives the backend's own
 * `message`. Unknown shapes (and every success body) pass through untouched.
 */
export function localizeUpstreamError(upstream: UpstreamResult): UpstreamResult {
  if (upstream.status < 400) return upstream;

  const localized = localizeErrorPayload({
    status: upstream.status,
    body: parseJson(upstream.body),
    headers: upstream.headers,
    includeDetails: isDevelopment,
  });

  return localized ? { ...upstream, body: localized } : upstream;
}
