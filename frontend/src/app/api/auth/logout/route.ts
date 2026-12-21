import { NextResponse, type NextRequest } from "next/server";

import { REFRESH_COOKIE, clearSessionCookies } from "@/lib/auth/cookies";
import { isSameOrigin } from "@/lib/csrf";
import { clientError } from "@/lib/errors";
import { errorResponse } from "@/lib/http/error-response";
import { callUpstream } from "@/lib/http/upstream";

/**
 * Logout revokes the refresh token upstream and always clears the cookies, even when the
 * backend is unreachable — a session the user asked to end must not survive a network blip.
 */
export async function POST(request: NextRequest) {
  if (!isSameOrigin(request)) {
    return errorResponse(clientError("CSRF_REJECTED", 403));
  }

  const refreshToken = request.cookies.get(REFRESH_COOKIE)?.value;

  if (refreshToken) {
    try {
      await callUpstream({
        path: "/api/v1/auth/logout",
        method: "POST",
        request,
        body: JSON.stringify({ refresh_token: refreshToken }),
        contentType: "application/json",
      });
    } catch {
      // Ignored on purpose: the cookies are cleared below regardless.
    }
  }

  const response = NextResponse.json({ ok: true });
  clearSessionCookies(response);
  return response;
}
