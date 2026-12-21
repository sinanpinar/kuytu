import type { NextRequest } from "next/server";

import { proxySessionRequest } from "@/lib/auth/upstream-session";

/**
 * BFF password change.
 *
 * The backend revokes every other session and answers with a rotated token pair; this route
 * writes it into fresh cookies so the caller stays signed in on this device. It goes through
 * the BFF (not the generic tunnel) because the response carries new session cookies.
 */
export async function POST(request: NextRequest) {
  return proxySessionRequest(request, { path: "/api/v1/auth/change-password" });
}
