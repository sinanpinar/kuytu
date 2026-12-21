import "server-only";

import { cookies } from "next/headers";

import type { components } from "@/lib/api/types";
import { ACCESS_COOKIE } from "@/lib/auth/cookies";
import { env } from "@/lib/env";
import { buildUpstreamHeaders } from "@/lib/http/client-ip";
import { isRoleAtLeast, type Role } from "@/lib/roles";

export type SessionUser = components["schemas"]["UserResponseDto"];

export type SessionClaims = {
  userId: number | null;
  role: string | null;
};

/** Re-exported so server code keeps one import; the implementation is pure (`lib/roles`). */
export { isRoleAtLeast };
export type { Role };

/** Reads the access token cookie. Read-only here: only route handlers may write cookies. */
export async function readAccessToken(): Promise<string | null> {
  const store = await cookies();
  return store.get(ACCESS_COOKIE)?.value ?? null;
}

/**
 * Decodes `sub`/`role` for rendering decisions only — never for authorisation. The signature
 * is not verified here; every decision that matters is re-checked by the backend.
 */
export function decodeAccessToken(token: string): SessionClaims {
  const payload = token.split(".")[1];
  if (!payload) return { userId: null, role: null };

  try {
    const json = JSON.parse(Buffer.from(payload, "base64url").toString("utf8")) as {
      sub?: unknown;
      role?: unknown;
    };
    const userId = typeof json.sub === "string" ? Number.parseInt(json.sub, 10) : Number(json.sub);
    return {
      userId: Number.isFinite(userId) ? userId : null,
      role: typeof json.role === "string" ? json.role : null,
    };
  } catch {
    return { userId: null, role: null };
  }
}

export async function getSessionClaims(): Promise<SessionClaims> {
  const token = await readAccessToken();
  return token ? decodeAccessToken(token) : { userId: null, role: null };
}

/**
 * Fresh profile from the backend.
 *
 * A distinction that matters: `"unauthorized"` means the session is genuinely gone (401/403),
 * while `"unavailable"` means the API could not answer (network error, 429, 5xx). Only the
 * first may clear cookies — treating a transient failure as a sign-out logs the reader out of
 * a perfectly valid session.
 */
export type CurrentUserResult =
  { status: "ok"; user: SessionUser } | { status: "unauthorized" } | { status: "unavailable" };

export async function fetchCurrentUser(accessToken: string): Promise<CurrentUserResult> {
  try {
    const response = await fetch(`${env.API_BASE_URL}/api/v1/users/me`, {
      headers: buildUpstreamHeaders({ accessToken, requestId: crypto.randomUUID() }),
      cache: "no-store",
      signal: AbortSignal.timeout(8_000),
    });

    if (response.status === 401 || response.status === 403) return { status: "unauthorized" };
    if (!response.ok) return { status: "unavailable" };
    return { status: "ok", user: (await response.json()) as SessionUser };
  } catch {
    return { status: "unavailable" };
  }
}
