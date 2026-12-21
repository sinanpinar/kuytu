import { PREF_COOKIE_MAX_AGE } from "@/lib/prefs";

/**
 * Preference cookies must be readable by the server (for the no-flash first paint) but they
 * are never secrets: they only describe how the visitor wants the page rendered.
 */
export function writePreferenceCookie(name: string, value: string) {
  const secure = window.location.protocol === "https:" ? "; Secure" : "";
  document.cookie = `${name}=${value}; Path=/; Max-Age=${PREF_COOKIE_MAX_AGE}; SameSite=Lax${secure}`;
}
