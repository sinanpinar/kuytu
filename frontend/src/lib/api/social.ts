import "server-only";

import { serverApi } from "@/lib/api/server";
import type { components } from "@/lib/api/types";
import {
  ANONYMOUS_SOCIAL_STATE,
  type SocialState,
  type SocialStateResult,
} from "@/lib/social-state";

/**
 * Social island state: personal flags plus the public counters.
 *
 * The flags are only meaningful for the current viewer, so nothing here is cached (ADR-03).
 * The counters are public — an anonymous visitor sees them too, which is what keeps the
 * numbers in place on the first paint instead of appearing after the first click.
 *
 * The shape lives in `lib/social-state.ts` (pure) because the client island imports it too.
 */
export type { SocialState, SocialStateResult };

type SocialStatePayload = components["schemas"]["SocialStateDto"];

function toState(payload: SocialStatePayload | undefined, fallback: SocialState): SocialState {
  if (!payload) return fallback;
  return {
    liked: payload.liked ?? false,
    likeCount: payload.like_count ?? 0,
    favorited: payload.favorited ?? false,
    favoriteCount: payload.favorite_count ?? 0,
    followed: payload.followed ?? false,
    followerCount: payload.follower_count ?? 0,
    followingCount: payload.following_count ?? 0,
  };
}

/**
 * Like/favorite/follow state for one story (anonymous allowed).
 *
 * A rejected token (401) is retried once without the header: the visitor then gets the public
 * counters and a sign-in prompt instead of a wrong "you liked this" state.
 */
export async function fetchStorySocialState(
  storyId: number,
  accessToken: string | null,
): Promise<SocialStateResult> {
  const { data, response } = await serverApi.GET("/api/v1/stories/{story_id}/social", {
    params: { path: { story_id: storyId } },
    ...(accessToken ? { headers: { authorization: `Bearer ${accessToken}` } } : {}),
    cache: "no-store",
  });

  if (data) return { state: toState(data, ANONYMOUS_SOCIAL_STATE), signedIn: Boolean(accessToken) };
  if (response.status === 401 && accessToken) {
    return fetchStorySocialState(storyId, null);
  }
  return { state: ANONYMOUS_SOCIAL_STATE, signedIn: false };
}

/** Follow state for an author profile (anonymous allowed). */
export async function fetchUserSocialState(
  userId: number,
  accessToken: string | null,
): Promise<SocialStateResult> {
  const { data, response } = await serverApi.GET("/api/v1/users/{user_id}/social", {
    params: { path: { user_id: userId } },
    ...(accessToken ? { headers: { authorization: `Bearer ${accessToken}` } } : {}),
    cache: "no-store",
  });

  if (data) return { state: toState(data, ANONYMOUS_SOCIAL_STATE), signedIn: Boolean(accessToken) };
  if (response.status === 401 && accessToken) {
    return fetchUserSocialState(userId, null);
  }
  return { state: ANONYMOUS_SOCIAL_STATE, signedIn: false };
}

export type PublicUser = components["schemas"]["UserPublicDto"];
export type TipConfig = components["schemas"]["TipConfigDto"];

/** One page of a follow list plus the total the pager and the tab labels show (ADR-137). */
export type PeoplePage = {
  people: PublicUser[];
  /** Total follows on this side, from `X-Total-Count` (`null` when the header is absent). */
  total: number | null;
};

function totalFrom(response: Response): number | null {
  const header = response.headers.get("x-total-count");
  if (header === null) return null;
  const parsed = Number.parseInt(header, 10);
  return Number.isFinite(parsed) ? parsed : null;
}

async function fetchPeople(
  userId: number,
  side: "followers" | "following",
  skip: number,
  limit: number,
): Promise<PeoplePage> {
  const path =
    side === "followers"
      ? ("/api/v1/users/{user_id}/followers" as const)
      : ("/api/v1/users/{user_id}/following" as const);
  const { data, response } = await serverApi.GET(path, {
    params: { path: { user_id: userId }, query: { skip, limit } },
    cache: "no-store",
  });
  return { people: data ?? [], total: totalFrom(response) };
}

/**
 * Followers or following as public profiles, newest follow first (anonymous allowed), with the
 * side's total from `X-Total-Count`.
 *
 * The endpoint answers `UserPublic` rows — it used to answer bare ids — so a page can render a
 * list without one request per name.
 */
export function fetchFollowers(userId: number, skip = 0, limit = 24): Promise<PeoplePage> {
  return fetchPeople(userId, "followers", skip, limit);
}

export function fetchFollowing(userId: number, skip = 0, limit = 24): Promise<PeoplePage> {
  return fetchPeople(userId, "following", skip, limit);
}

/** Public tip bounds and fee (no session needed). */
export async function fetchTipConfig(): Promise<TipConfig | null> {
  const { data } = await serverApi.GET("/api/v1/tips/config", { cache: "no-store" });
  return data ?? null;
}
