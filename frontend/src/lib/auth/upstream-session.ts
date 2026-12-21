import "server-only";

import { NextResponse, type NextRequest } from "next/server";

import { applySessionCookies } from "@/lib/auth/cookies";
import { readAccessToken } from "@/lib/auth/session";
import { isSameOrigin } from "@/lib/csrf";
import { clientError, networkError, normalizeError } from "@/lib/errors";
import { errorResponse } from "@/lib/http/error-response";
import { parseJson, readJsonObject } from "@/lib/http/request-body";
import { callUpstream } from "@/lib/http/upstream";

type TokenPayload = {
  access_token?: unknown;
  refresh_token?: unknown;
  expires_in?: unknown;
  refresh_expires_in?: unknown;
  user?: unknown;
};

/**
 * Forward a JSON body to an auth endpoint that answers with a token pair, then turn that pair
 * into httpOnly cookies and return only `{ user }`.
 *
 * Login, sign-up confirmation and the password change share this shape; keeping it in one place
 * means the cookie rules (path, lifetime, legacy cleanup) can never drift between them, and the
 * browser never sees a token.
 */
export async function proxySessionRequest(
  request: NextRequest,
  options: { path: string; status?: number },
): Promise<NextResponse> {
  if (!isSameOrigin(request)) {
    return errorResponse(clientError("CSRF_REJECTED", 403));
  }

  const body = await readJsonObject(request);
  if (!body) {
    return errorResponse(clientError("VALIDATION_ERROR", 422));
  }

  // Login and sign-up confirmation have no session yet; the password change does, and the
  // upstream must see the same caller that the page rendered for.
  const accessToken = await readAccessToken();

  let upstream;
  try {
    upstream = await callUpstream({
      path: options.path,
      method: "POST",
      accessToken,
      request,
      body: JSON.stringify(body),
      contentType: "application/json",
    });
  } catch {
    return errorResponse(networkError());
  }

  const data = parseJson(upstream.body);

  if (upstream.status >= 400) {
    return errorResponse(
      normalizeError({ status: upstream.status, body: data, headers: upstream.headers }),
    );
  }

  const payload = (data ?? {}) as TokenPayload;
  const accessMaxAgeSeconds = Number(payload.expires_in);
  const refreshMaxAgeSeconds = Number(payload.refresh_expires_in);
  if (
    typeof payload.access_token !== "string" ||
    typeof payload.refresh_token !== "string" ||
    !Number.isFinite(accessMaxAgeSeconds) ||
    accessMaxAgeSeconds <= 0 ||
    !Number.isFinite(refreshMaxAgeSeconds) ||
    refreshMaxAgeSeconds <= 0
  ) {
    return errorResponse(clientError("CLIENT_UNEXPECTED", 502));
  }

  const response = NextResponse.json({ user: payload.user }, { status: options.status ?? 200 });
  applySessionCookies(response, {
    accessToken: payload.access_token,
    refreshToken: payload.refresh_token,
    accessMaxAgeSeconds,
    refreshMaxAgeSeconds,
  });
  return response;
}
