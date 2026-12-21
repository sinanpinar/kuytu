/**
 * Sanitises the `?next=` parameter used after login/register.
 *
 * Only same-origin relative paths are allowed: anything absolute, protocol-relative (`//`) or
 * containing a backslash falls back to the account page, so the form can never become an open
 * redirect (memory-bank/reference/frontend.md).
 */
export function safeNextPath(value: string | string[] | undefined, fallback = "/account"): string {
  const raw = Array.isArray(value) ? value[0] : value;
  if (!raw) return fallback;
  if (!raw.startsWith("/") || raw.startsWith("//")) return fallback;
  if (raw.includes("\\")) return fallback;
  return raw;
}
