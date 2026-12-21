export type RefreshResult = {
  accessToken: string;
  refreshToken: string;
  accessMaxAgeSeconds: number;
  refreshMaxAgeSeconds: number;
};

type RefreshDeps = {
  apiBaseUrl: string;
  /** Injected in tests so the single-flight rule can be proven without a server. */
  fetchImpl?: typeof fetch;
};

/**
 * One in-flight refresh per refresh-token value, process-wide.
 *
 * The backend rotates refresh tokens and treats a second use of the same token as theft (it
 * revokes the whole family). Parallel callers therefore must share one upstream call instead
 * of racing each other. Cookie writes are deliberately *not* done here: Next.js only allows
 * cookie mutation in route handlers, server actions and `proxy.ts`, so each route handler
 * applies the result to its own response (ADR-23).
 */
const inflight = new Map<string, Promise<RefreshResult | null>>();

/**
 * Successful results stay addressable by the *old* token for a short window. Requests that
 * were already in flight (another tab, a burst of calls) arrive with the pre-rotation cookie
 * after the first refresh settled; without this cache they would replay the old token and trip
 * the backend's reuse detection, which revokes the whole family.
 */
const RECENT_TTL_MS = 10_000;
const recent = new Map<string, { result: RefreshResult; expiresAt: number }>();

function readRecent(refreshToken: string): RefreshResult | null {
  const entry = recent.get(refreshToken);
  if (!entry) return null;
  if (entry.expiresAt <= Date.now()) {
    recent.delete(refreshToken);
    return null;
  }
  return entry.result;
}

function rememberRecent(refreshToken: string, result: RefreshResult): void {
  const now = Date.now();
  for (const [token, entry] of recent) {
    if (entry.expiresAt <= now) recent.delete(token);
  }
  recent.set(refreshToken, { result, expiresAt: now + RECENT_TTL_MS });
}

async function requestRefresh(
  refreshToken: string,
  { apiBaseUrl, fetchImpl = fetch }: RefreshDeps,
): Promise<RefreshResult | null> {
  try {
    const response = await fetchImpl(`${apiBaseUrl}/api/v1/auth/refresh`, {
      method: "POST",
      headers: { "content-type": "application/json", accept: "application/json" },
      body: JSON.stringify({ refresh_token: refreshToken }),
      cache: "no-store",
    });

    if (!response.ok) return null;

    const data: unknown = await response.json();
    if (!data || typeof data !== "object") return null;

    const { access_token: accessToken, refresh_token: refreshTokenNext } = data as {
      access_token?: unknown;
      refresh_token?: unknown;
    };
    const accessMaxAgeSeconds = Number((data as { expires_in?: unknown }).expires_in);
    const refreshMaxAgeSeconds = Number(
      (data as { refresh_expires_in?: unknown }).refresh_expires_in,
    );

    if (
      typeof accessToken !== "string" ||
      typeof refreshTokenNext !== "string" ||
      !Number.isFinite(accessMaxAgeSeconds) ||
      accessMaxAgeSeconds <= 0 ||
      !Number.isFinite(refreshMaxAgeSeconds) ||
      refreshMaxAgeSeconds <= 0
    ) {
      return null;
    }

    return {
      accessToken,
      refreshToken: refreshTokenNext,
      accessMaxAgeSeconds,
      refreshMaxAgeSeconds,
    };
  } catch {
    // A network failure is treated like an invalid token: the caller clears the session.
    return null;
  }
}

export function refreshSession(
  refreshToken: string,
  deps: RefreshDeps,
): Promise<RefreshResult | null> {
  const cached = readRecent(refreshToken);
  if (cached) return Promise.resolve(cached);

  const pending = inflight.get(refreshToken);
  if (pending) return pending;

  const promise = requestRefresh(refreshToken, deps).then((result) => {
    if (result) rememberRecent(refreshToken, result);
    return result;
  });

  const tracked = promise.finally(() => {
    // Only drop the entry if it still points at this promise (a newer refresh may have won).
    if (inflight.get(refreshToken) === tracked) inflight.delete(refreshToken);
  });

  inflight.set(refreshToken, tracked);
  return tracked;
}

/** Test seam: how many refreshes are currently in flight (always 0 outside a burst). */
export function inflightRefreshCount(): number {
  return inflight.size;
}
