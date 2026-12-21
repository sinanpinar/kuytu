import type { NextRequest } from "next/server";

import { proxySessionRequest } from "@/lib/auth/upstream-session";

/**
 * BFF sign-up confirmation — step 2.
 *
 * The backend creates the account here and answers `201` with a token pair; this route turns
 * that pair into httpOnly cookies, so the session exists only after the address proved itself.
 */
export async function POST(request: NextRequest) {
  return proxySessionRequest(request, {
    path: "/api/v1/auth/register/confirm",
    status: 201,
  });
}
