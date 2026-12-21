import type { NextRequest } from "next/server";
import { revalidateTag } from "next/cache";

import {
  ACCESS_COOKIE,
  REFRESH_COOKIE,
  applySessionCookies,
  clearSessionCookies,
} from "@/lib/auth/cookies";
import { refreshSession } from "@/lib/auth/refresh";
import { decodeAccessToken } from "@/lib/auth/session";
import { tagsToInvalidate } from "@/lib/cache/invalidation";
import { isJsonContentType, isSameOrigin } from "@/lib/csrf";
import { env } from "@/lib/env";
import { clientError, networkError } from "@/lib/errors";
import { errorResponse } from "@/lib/http/error-response";
import {
  callUpstream,
  localizeUpstreamError,
  passThrough,
  type UpstreamResult,
} from "@/lib/http/upstream";

type Context = { params: Promise<{ path: string[] }> };

const SAFE_METHODS = new Set(["GET", "HEAD", "OPTIONS"]);
const ALLOWED_PREFIX = "api/v1/";

/**
 * Expire the server-side cache entries a successful mutation dirtied (`lib/cache/invalidation`).
 *
 * `revalidateTag(tag, { expire: 0 })` is the immediate form: the next request blocks on fresh data
 * instead of serving the stale copy, which is what "I saved it and it did not change" needs.
 */
function invalidateAfterMutation(
  path: string,
  method: string,
  accessToken: string | null,
  upstream: UpstreamResult,
): void {
  if (SAFE_METHODS.has(method) || upstream.status >= 400) return;

  const actorId = accessToken ? decodeAccessToken(accessToken).userId : null;
  for (const tag of tagsToInvalidate(path, method, actorId)) {
    revalidateTag(tag, { expire: 0 });
  }
}

/**
 * Same-origin API tunnel for the browser. Adds the Bearer token, forwards the real client IP
 * and `X-Request-ID`, retries exactly once after a single-flight refresh when the access
 * token has expired, and expires the server-side cache tags a successful mutation dirtied.
 */
async function handle(request: NextRequest, context: Context) {
  const { path } = await context.params;
  const method = request.method.toUpperCase();
  const mutating = !SAFE_METHODS.has(method);

  if (mutating) {
    if (!isSameOrigin(request)) return errorResponse(clientError("CSRF_REJECTED", 403));
    // A bodyless mutation (DELETE) carries no form payload, so the content-type guard only
    // applies when there is a body; the same-origin check above still runs for every call.
    const length = Number.parseInt(request.headers.get("content-length") ?? "0", 10);
    const hasBody = length > 0 || request.headers.has("transfer-encoding");
    if (hasBody && !isJsonContentType(request)) {
      return errorResponse(clientError("CSRF_REJECTED", 403));
    }
  }

  const joined = path.join("/");
  // Only the versioned API is reachable; anything else (or a traversal attempt) is a 404.
  if (
    !joined.startsWith(ALLOWED_PREFIX) ||
    joined.split("/").some((part) => part === ".." || part === ".")
  ) {
    return errorResponse(clientError("NOT_FOUND", 404));
  }

  const target = `/${joined}${request.nextUrl.search}`;
  // An empty body must not be forwarded as JSON: FastAPI would parse "" and reject it.
  const body = mutating ? (await request.text()) || undefined : undefined;
  const contentType = body ? "application/json" : undefined;
  const accessToken = request.cookies.get(ACCESS_COOKIE)?.value ?? null;

  /** Relay one upstream answer, expiring the cache tags a successful mutation dirtied. */
  function finish(result: UpstreamResult, token: string | null) {
    invalidateAfterMutation(target, method, token, result);
    return passThrough(localizeUpstreamError(result));
  }

  let upstream;
  try {
    upstream = await callUpstream({
      path: target,
      method,
      accessToken,
      request,
      body,
      contentType,
    });
  } catch {
    return errorResponse(networkError());
  }

  if (upstream.status === 401) {
    const refreshToken = request.cookies.get(REFRESH_COOKIE)?.value;

    if (refreshToken) {
      const result = await refreshSession(refreshToken, { apiBaseUrl: env.API_BASE_URL });

      if (!result) {
        // Refresh failed: the session is gone, so clear it and report the original 401.
        const response = finish(upstream, accessToken);
        clearSessionCookies(response);
        return response;
      }

      try {
        upstream = await callUpstream({
          path: target,
          method,
          accessToken: result.accessToken,
          request,
          body,
          contentType,
        });
      } catch {
        return errorResponse(networkError());
      }

      const response = finish(upstream, result.accessToken);
      // A second 401 is final, but the rotated pair is still valid for other calls.
      applySessionCookies(response, result);
      return response;
    }
  }

  return finish(upstream, accessToken);
}

export {
  handle as DELETE,
  handle as GET,
  handle as HEAD,
  handle as OPTIONS,
  handle as PATCH,
  handle as POST,
  handle as PUT,
};
