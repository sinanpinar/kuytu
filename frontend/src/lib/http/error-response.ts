import "server-only";

import { NextResponse } from "next/server";

import { isDevelopment } from "@/lib/env";
import type { ApiError } from "@/lib/errors";

/**
 * Single place that turns an `ApiError` into a BFF response. The English `message` is always
 * sent, together with the request `field` a validation error belongs to (so a form can bind it);
 * the raw backend text (`details`) only leaves the server in development.
 */
export function errorResponse(error: ApiError): NextResponse {
  const body = {
    error: {
      code: error.code,
      message: error.message,
      ...(error.field ? { field: error.field } : {}),
      ...(error.requestId ? { requestId: error.requestId } : {}),
      ...(isDevelopment && error.details ? { details: error.details } : {}),
    },
  };

  const response = NextResponse.json(body, { status: error.status });

  if (error.retryAfter !== undefined) {
    response.headers.set("Retry-After", String(error.retryAfter));
  }
  if (error.requestId) {
    response.headers.set("X-Request-ID", error.requestId);
  }

  return response;
}
