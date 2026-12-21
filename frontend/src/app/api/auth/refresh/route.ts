import { NextResponse, type NextRequest } from "next/server";

import { REFRESH_COOKIE, applySessionCookies, clearSessionCookies } from "@/lib/auth/cookies";
import { refreshSession } from "@/lib/auth/refresh";
import { isSameOrigin } from "@/lib/csrf";
import { env } from "@/lib/env";
import { clientError } from "@/lib/errors";
import { errorResponse } from "@/lib/http/error-response";

/**
 * Single-flight refresh entry point for the browser. Parallel callers share one upstream
 * rotation (see `lib/auth/refresh.ts`), so the backend never sees the same token twice.
 * Page navigations are handled by `proxy.ts`, which rotates before the page renders.
 */
export async function POST(request: NextRequest) {
  if (!isSameOrigin(request)) {
    return errorResponse(clientError("CSRF_REJECTED", 403));
  }

  const refreshToken = request.cookies.get(REFRESH_COOKIE)?.value;

  if (!refreshToken) {
    const response = errorResponse(clientError("UNAUTHORIZED", 401));
    clearSessionCookies(response);
    return response;
  }

  const result = await refreshSession(refreshToken, { apiBaseUrl: env.API_BASE_URL });

  if (!result) {
    const response = errorResponse(clientError("UNAUTHORIZED", 401));
    clearSessionCookies(response);
    return response;
  }

  const response = NextResponse.json({ ok: true });
  applySessionCookies(response, result);
  return response;
}
