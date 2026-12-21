import type { NextRequest } from "next/server";

import { proxySessionRequest } from "@/lib/auth/upstream-session";

/**
 * BFF login: calls the backend, keeps both tokens in httpOnly cookies and returns only the
 * user object. The tokens never appear in this response body.
 */
export async function POST(request: NextRequest) {
  return proxySessionRequest(request, { path: "/api/v1/auth/login" });
}
