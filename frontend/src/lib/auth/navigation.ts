/**
 * Moving between the three auth screens.
 *
 * `/login`, `/register` and `/forgot-password` are real routes *and* the targets of the
 * intercepting copies in `app/@modal/(.)…`. That interception matches any soft navigation to the
 * segment, whatever page it started from — so a `next/link` from the login **page** would open the
 * register **modal** on top of it instead of the register page (ADR-026).
 *
 * The rule this module encodes:
 *
 * - inside a modal, switching screens is a `router.replace`, so the dialog stays mounted and just
 *   swaps its form (`AuthSwitchLink` does that);
 * - on a full page, switching screens is a document load, which is the one navigation the
 *   interceptor cannot catch.
 */

export type AuthScreen = "login" | "register" | "forgot-password";

/** The path of an auth screen, carrying `?next=` when the caller had one. */
export function authPath(screen: AuthScreen, next?: string): string {
  return next ? `/${screen}?next=${encodeURIComponent(next)}` : `/${screen}`;
}

/**
 * Load an auth screen as a full page.
 *
 * `window.location.assign` rather than `router.push`: an intercepted route only matches a client
 * router transition, and this is exactly the case where the page must win. It also clears the
 * client router cache, so the page that renders cannot be a stale payload from before the user was
 * signed out.
 */
export function goToAuthScreen(screen: AuthScreen, next?: string): void {
  window.location.assign(authPath(screen, next));
}
