/**
 * CSRF defence for the BFF. Cookies are `SameSite=Lax`, which blocks cross-site POSTs in
 * modern browsers; this check closes the gap for older clients and for form-encoded posts.
 */

type RequestLike = {
  headers: { get(name: string): string | null };
};

/**
 * True when the request comes from our own origin. A missing `Origin` is accepted (same-origin
 * navigation and older browsers omit it and `SameSite` still applies); a present `Origin` must
 * match the host the request was addressed to.
 */
export function isSameOrigin(request: RequestLike): boolean {
  const host = request.headers.get("x-forwarded-host") ?? request.headers.get("host");
  if (!host) return false;

  const origin = request.headers.get("origin");
  if (!origin) return true;

  try {
    return new URL(origin).host === host;
  } catch {
    return false;
  }
}

/** Mutating proxy calls must be JSON: a classic HTML form cannot send that content type. */
export function isJsonContentType(request: RequestLike): boolean {
  const contentType = request.headers.get("content-type") ?? "";
  return contentType.toLowerCase().split(";")[0]?.trim() === "application/json";
}
