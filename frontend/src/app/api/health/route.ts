import { NextResponse } from "next/server";

/** Liveness endpoint for the container healthcheck (added to docker-compose in Phase 9). */
export function GET() {
  return NextResponse.json({ status: "ok" });
}
