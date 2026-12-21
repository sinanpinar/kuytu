"use client";

import { useQuery } from "@tanstack/react-query";

import { fetchSession, type SessionUser } from "@/lib/auth/client";

export const SESSION_QUERY_KEY = ["session"] as const;

type SessionState = {
  user: SessionUser | null;
  isLoading: boolean;
};

/**
 * Client session state from `GET /api/auth/me`. The BFF answers `204` for anonymous visitors,
 * so "not signed in" is a normal state, not an error. The server-rendered shell never depends
 * on this: personalized data stays in client islands (ADR-03).
 *
 * A failed read (503 from a rate-limited or briefly unavailable API) **throws**, so TanStack
 * Query keeps the previous user instead of flipping the whole UI to "signed out" — a transient
 * upstream error must not look like a logout.
 */
export function useSession(): SessionState {
  const query = useQuery({
    queryKey: SESSION_QUERY_KEY,
    queryFn: async () => {
      const result = await fetchSession();
      if (!result.ok) throw new Error(result.message);
      return result.data?.user ?? null;
    },
    retry: 2,
    retryDelay: (attempt) => Math.min(1_000 * 2 ** attempt, 8_000),
    staleTime: 60_000,
  });

  return { user: query.data ?? null, isLoading: query.isLoading };
}
