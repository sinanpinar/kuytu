import "server-only";

import { connection } from "next/server";
import { notFound, redirect } from "next/navigation";

import {
  decodeAccessToken,
  fetchCurrentUser,
  isRoleAtLeast,
  readAccessToken,
  type SessionUser,
} from "@/lib/auth/session";

/**
 * Role guard for the moderation and admin areas. A missing session goes to login with a `next`
 * path; an authenticated user without the role gets a 404 instead of a "forbidden" page, so the
 * routes do not advertise themselves. The backend re-checks every action.
 *
 * When the API cannot answer (network error, 429, 5xx) the role falls back to the access token's
 * claim — the same policy as `src/proxy.ts`. A transient upstream failure must not turn a
 * moderator's own area into an error page or a 404; the backend still enforces every action, so
 * the claim is a rendering hint, not an authorisation.
 */
export async function requireRole(
  required: "moderator" | "admin",
  nextPath: string,
): Promise<SessionUser | null> {
  await connection();

  const token = await readAccessToken();
  if (!token) redirect(`/login?next=${encodeURIComponent(nextPath)}`);

  const result = await fetchCurrentUser(token);

  if (result.status === "ok") {
    if (!isRoleAtLeast(result.user.role, required)) notFound();
    return result.user;
  }

  if (result.status === "unavailable") {
    if (!isRoleAtLeast(decodeAccessToken(token).role, required)) notFound();
    return null;
  }

  // `unauthorized`: the session is really gone (the proxy already tried to rotate it).
  redirect(`/login?next=${encodeURIComponent(nextPath)}`);
}
