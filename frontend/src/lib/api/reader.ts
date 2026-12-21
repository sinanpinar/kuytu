import "server-only";

import { serverApi } from "@/lib/api/server";
import type { components } from "@/lib/api/types";

export type ChapterBody = components["schemas"]["ChapterDto"];
export type Wallet = components["schemas"]["WalletDto"];
export type Notification = components["schemas"]["NotificationDto"];
export type Comment = components["schemas"]["CommentDto"];

export type ChapterResult =
  | { kind: "ok"; chapter: ChapterBody }
  | { kind: "locked" }
  | { kind: "missing" }
  | { kind: "unauthenticated" };

/**
 * Chapter body for the reader. Deliberately **not** cached: the payload depends on the session
 * (paid chapters answer `402 CHAPTER_LOCKED`), and personalized data must not enter the cache
 * (ADR-03).
 */
export async function fetchChapterBody(
  storyId: number,
  chapterId: number,
  accessToken: string | null,
): Promise<ChapterResult> {
  const { data, response } = await serverApi.GET(
    "/api/v1/stories/{story_id}/chapters/{chapter_id}",
    {
      params: { path: { story_id: storyId, chapter_id: chapterId } },
      ...(accessToken ? { headers: { authorization: `Bearer ${accessToken}` } } : {}),
      cache: "no-store",
    },
  );

  if (data) return { kind: "ok", chapter: data };
  if (response.status === 402) return { kind: "locked" };
  if (response.status === 401) return { kind: "unauthenticated" };
  return { kind: "missing" };
}

/** Wallet balance for the paywall; `null` when the session or the backend is unavailable. */
export async function getWalletBalance(accessToken: string): Promise<number | null> {
  const { data } = await serverApi.GET("/api/v1/wallet", {
    params: { query: { limit: 1 } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data?.balance ?? null;
}

export async function getNotifications(
  accessToken: string,
  options: { unreadOnly?: boolean; skip?: number; limit?: number } = {},
): Promise<Notification[]> {
  const { unreadOnly = false, skip = 0, limit = 50 } = options;
  const { data } = await serverApi.GET("/api/v1/notifications", {
    params: { query: { limit, skip, ...(unreadOnly ? { unread_only: true } : {}) } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}

/** Unread total for the header badge; `0` when the API is briefly unavailable. */
export async function getUnreadNotificationCount(accessToken: string): Promise<number> {
  const { data } = await serverApi.GET("/api/v1/notifications/unread-count", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data?.count ?? 0;
}

/** `GET /blocklist` returns plain user ids. */
export async function getBlockedUserIds(accessToken: string): Promise<number[]> {
  const { data } = await serverApi.GET("/api/v1/blocklist", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}

/**
 * The caller's favourited story ids, newest first.
 *
 * The endpoint answers ids only (no total, no story rows), so the library page asks for one row
 * more than it renders to know whether a next page exists (ADR-139). `limit` is capped at the
 * backend's `PAGINATION_MAX_LIMIT` (100 by default).
 */
export async function getFavoriteStoryIds(
  accessToken: string,
  userId: number,
  options: { skip?: number; limit?: number } = {},
): Promise<number[]> {
  const { skip = 0, limit = 100 } = options;
  const { data } = await serverApi.GET("/api/v1/users/{user_id}/favorites", {
    params: { path: { user_id: userId }, query: { skip, limit } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}
