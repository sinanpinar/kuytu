import { NextResponse, type NextRequest } from "next/server";

import {
  ACCESS_COOKIE,
  REFRESH_COOKIE,
  applySessionCookies,
  clearSessionCookies,
} from "@/lib/auth/cookies";
import { refreshSession } from "@/lib/auth/refresh";
import { fetchCurrentUser } from "@/lib/auth/session";
import { messageForCode } from "@/lib/errors";
import { env } from "@/lib/env";

/**
 * Session endpoint for the client. `204` means "not signed in" and is a normal answer, not an
 * error: the UI renders the anonymous variant. An expired access token triggers one
 * single-flight refresh before giving up.
 */
export async function GET(request: NextRequest) {
  const accessToken = request.cookies.get(ACCESS_COOKIE)?.value;
  const refreshToken = request.cookies.get(REFRESH_COOKIE)?.value;

  let result = accessToken
    ? await fetchCurrentUser(accessToken)
    : ({ status: "unauthorized" } as const);
  let refreshed: Awaited<ReturnType<typeof refreshSession>> = null;

  // No access cookie is the normal state after it expires. The refresh cookie is what keeps
  // the session alive, so try it before reporting the visitor as anonymous. Only a real 401
  // counts as "gone": a 429 or a 5xx must never end a valid session.
  if (result.status === "unauthorized" && refreshToken) {
    const rotated = await refreshSession(refreshToken, { apiBaseUrl: env.API_BASE_URL });
    if (rotated) {
      refreshed = rotated;
      result = await fetchCurrentUser(rotated.accessToken);
    }
  }

  if (result.status === "ok") {
    const response = NextResponse.json({ user: result.user });
    if (refreshed) {
      applySessionCookies(response, refreshed);
    }
    return response;
  }

  // The API could not answer (network, 429, 5xx). Answer 503 **without** clearing cookies: a
  // transient failure must not sign the visitor out, and the client keeps its last known user.
  if (result.status === "unavailable") {
    return NextResponse.json(
      {
        error: {
          code: "UPSTREAM_UNAVAILABLE",
          message: messageForCode("UPSTREAM_UNAVAILABLE"),
        },
      },
      { status: 503 },
    );
  }

  const response = new NextResponse(null, { status: 204 });
  clearSessionCookies(response);
  return response;
}
