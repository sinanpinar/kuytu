import { NextResponse, type NextRequest } from "next/server";

import { ACCESS_COOKIE, clearSessionCookies } from "@/lib/auth/cookies";
import { isSameOrigin } from "@/lib/csrf";
import { clientError } from "@/lib/errors";
import { errorResponse } from "@/lib/http/error-response";
import { callUpstream } from "@/lib/http/upstream";

/**
 * Revokes every refresh token of the current user. Like logout, cookies are cleared even if
 * the backend call fails.
 */
export async function POST(request: NextRequest) {
  if (!isSameOrigin(request)) {
    return errorResponse(clientError("CSRF_REJECTED", 403));
  }

  const accessToken = request.cookies.get(ACCESS_COOKIE)?.value;

  if (accessToken) {
    try {
      await callUpstream({
        path: "/api/v1/auth/logout-all",
        method: "POST",
        request,
        accessToken,
      });
    } catch {
      // Ignored on purpose: the cookies are cleared below regardless.
    }
  }

  const response = NextResponse.json({ ok: true });
  clearSessionCookies(response);
  return response;
}
