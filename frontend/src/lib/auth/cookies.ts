import "server-only";

import type { NextResponse } from "next/server";

import { env } from "@/lib/env";

export const ACCESS_COOKIE = "kuytu_at";
export const REFRESH_COOKIE = "kuytu_rt";

/**
 * Refresh cookie path. It must cover pages as well as `/api`: the proxy rotates an expired
 * access token before rendering a page, and a `/api`-only cookie would never reach it. It stays
 * httpOnly and SameSite=Lax, so JavaScript still cannot read it.
 */
export const REFRESH_COOKIE_PATH = "/";
/** Old path used before the proxy-based rotation; expired on every session write. */
const LEGACY_REFRESH_COOKIE_PATH = "/api";

/** Cookie lifetimes mirror the backend token lifetimes and come from its token response. */
export type SessionTokens = {
  accessToken: string;
  refreshToken: string;
  accessMaxAgeSeconds: number;
  refreshMaxAgeSeconds: number;
};

function baseOptions(path: string) {
  return {
    httpOnly: true,
    sameSite: "lax" as const,
    secure: env.COOKIE_SECURE,
    path,
  };
}

/**
 * Writes the session cookies onto a route-handler response. `Secure` follows `COOKIE_SECURE`
 * because a production deployment over HTTPS sets it, while local production builds over
 * plain HTTP (e2e) must still work.
 */
export function applySessionCookies(response: NextResponse, tokens: SessionTokens): void {
  response.cookies.set({
    name: ACCESS_COOKIE,
    value: tokens.accessToken,
    ...baseOptions("/"),
    maxAge: tokens.accessMaxAgeSeconds,
  });
  // Remove the pre-proxy `/api` cookie so a stale duplicate cannot shadow the new one.
  response.cookies.set({
    name: REFRESH_COOKIE,
    value: "",
    ...baseOptions(LEGACY_REFRESH_COOKIE_PATH),
    maxAge: 0,
  });
  response.cookies.set({
    name: REFRESH_COOKIE,
    value: tokens.refreshToken,
    ...baseOptions(REFRESH_COOKIE_PATH),
    maxAge: tokens.refreshMaxAgeSeconds,
  });
}

export function clearSessionCookies(response: NextResponse): void {
  response.cookies.set({ name: ACCESS_COOKIE, value: "", ...baseOptions("/"), maxAge: 0 });
  response.cookies.set({
    name: REFRESH_COOKIE,
    value: "",
    ...baseOptions(LEGACY_REFRESH_COOKIE_PATH),
    maxAge: 0,
  });
  response.cookies.set({
    name: REFRESH_COOKIE,
    value: "",
    ...baseOptions(REFRESH_COOKIE_PATH),
    maxAge: 0,
  });
}
