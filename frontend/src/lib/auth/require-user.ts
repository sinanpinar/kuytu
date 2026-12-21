import "server-only";

import { connection } from "next/server";
import { redirect } from "next/navigation";

import { fetchCurrentUser, readAccessToken, type SessionUser } from "@/lib/auth/session";

/**
 * Server guard for account pages. A missing or expired session goes to `/login` with the
 * original path as `?next=`, so the visitor lands where they wanted after signing in.
 *
 * `connection()` marks the page as request-time: the session check must never run while Next
 * prerenders the static shell (it reads cookies and generates a request id).
 */
export async function requireUser(nextPath: string): Promise<SessionUser> {
  await connection();

  const token = await readAccessToken();
  const result = token ? await fetchCurrentUser(token) : { status: "unauthorized" as const };

  // A transient API failure is not a sign-out: the proxy rotated the refresh cookie before this
  // page rendered, so "unavailable" means "try again", not "go to login".
  if (result.status === "unavailable") {
    throw new Error("The account could not be loaded right now.");
  }
  if (result.status === "unauthorized") {
    redirect(`/login?next=${encodeURIComponent(nextPath)}`);
  }

  return result.user;
}
