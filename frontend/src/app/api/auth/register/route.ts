import { NextResponse, type NextRequest } from "next/server";

import { isSameOrigin } from "@/lib/csrf";
import { clientError, networkError, normalizeError } from "@/lib/errors";
import { errorResponse } from "@/lib/http/error-response";
import { parseJson, readJsonObject } from "@/lib/http/request-body";
import { callUpstream } from "@/lib/http/upstream";

/**
 * BFF register — step 1.
 *
 * The backend creates nothing yet; it answers `202` with the pending registration id (and, in
 * development, the mailed code). No cookie is set here: the session starts only when the code
 * is confirmed (`/api/auth/register/confirm`).
 */
export async function POST(request: NextRequest) {
  if (!isSameOrigin(request)) {
    return errorResponse(clientError("CSRF_REJECTED", 403));
  }

  const body = await readJsonObject(request);
  if (!body) {
    return errorResponse(clientError("VALIDATION_ERROR", 422));
  }

  let upstream;
  try {
    upstream = await callUpstream({
      path: "/api/v1/auth/register",
      method: "POST",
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

  return NextResponse.json(data ?? {}, { status: upstream.status });
}
