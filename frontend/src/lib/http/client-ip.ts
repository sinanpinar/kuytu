/**
 * Client address and upstream header rules for the BFF.
 *
 * The backend rate-limits per IP, so the address we forward must be the real client — never a
 * value the browser made up. Everything here is a pure function so the rules are unit-tested
 * instead of trusted.
 */

const IPV4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;
const IPV6 = /^[0-9a-f]{0,4}(:[0-9a-f]{0,4}){2,7}$/i;

/** Backend accepts `[A-Za-z0-9._:-]{1,64}`; anything else is replaced by a fresh UUID. */
const REQUEST_ID = /^[A-Za-z0-9._:-]{1,64}$/;

export function isIpAddress(value: string): boolean {
  if (IPV4.test(value)) {
    return value.split(".").every((octet) => Number(octet) <= 255);
  }
  return IPV6.test(value);
}

type ResolveInput = {
  /** Raw `X-Forwarded-For` header as received by Next.js. */
  forwardedFor?: string | null;
  /** `X-Real-IP`, set by our own reverse proxy. */
  realIp?: string | null;
  /** True only when a proxy we control sits in front (TRUST_UPSTREAM_PROXY=1). */
  trustUpstreamProxy: boolean;
};

/**
 * Returns the address to forward upstream, or `null` when no trustworthy address exists.
 *
 * - Without a trusted proxy in front, header values are attacker-controlled → `null`, so the
 *   backend falls back to the socket address instead of a spoofed bucket.
 * - With a trusted proxy, the **last** hop is the address our proxy appended; earlier hops are
 *   client-supplied and are ignored.
 */
export function resolveClientIp({
  forwardedFor,
  realIp,
  trustUpstreamProxy,
}: ResolveInput): string | null {
  if (!trustUpstreamProxy) return null;

  if (forwardedFor) {
    const hops = forwardedFor
      .split(",")
      .map((hop) => hop.trim())
      .filter((hop) => hop.length > 0);

    for (let index = hops.length - 1; index >= 0; index -= 1) {
      const hop = hops[index];
      if (hop && isIpAddress(hop)) return hop;
    }
  }

  const trimmedRealIp = realIp?.trim();
  if (trimmedRealIp && isIpAddress(trimmedRealIp)) return trimmedRealIp;

  return null;
}

export function isValidRequestId(value: string | null | undefined): value is string {
  return typeof value === "string" && REQUEST_ID.test(value);
}

type UpstreamHeaderInput = {
  accessToken?: string | null;
  clientIp?: string | null;
  requestId: string;
  contentType?: string;
  accept?: string;
};

/**
 * Builds the header set for one upstream call. Cookies, `Origin` and any client-supplied
 * `X-Forwarded-For` are intentionally never forwarded.
 */
export function buildUpstreamHeaders({
  accessToken,
  clientIp,
  requestId,
  contentType,
  accept = "application/json",
}: UpstreamHeaderInput): Headers {
  const headers = new Headers({ accept, "x-request-id": requestId });

  if (contentType) headers.set("content-type", contentType);
  if (accessToken) headers.set("authorization", `Bearer ${accessToken}`);
  // Single value, never appended: one bucket per real client.
  if (clientIp) headers.set("x-forwarded-for", clientIp);

  return headers;
}
