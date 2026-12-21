import "server-only";

import { serverApi } from "@/lib/api/server";
import type { components } from "@/lib/api/types";

export type StudioStory = components["schemas"]["StoryDto"];
export type StudioStoryListItem = components["schemas"]["StoryListDto"];
export type StudioChapterList = components["schemas"]["ChapterListDto"];
export type StudioChapter = components["schemas"]["ChapterDto"];
export type EarningsSummary = components["schemas"]["EarningsSummaryDto"];
export type PayoutRequest = components["schemas"]["PayoutRequestDto"];
export type AutosaveDraft = { content: string; version: number; saved_at: string };

/**
 * Studio reads are per-author and must never enter a cache: they include drafts, and the
 * backend answers them for any caller (BUG-006). Ownership is checked against `author_id` in
 * the page before anything renders.
 */
export async function getStudioStory(
  accessToken: string,
  storyId: number,
): Promise<StudioStory | null> {
  const { data, response } = await serverApi.GET("/api/v1/stories/{story_id}", {
    params: { path: { story_id: storyId } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  if (response.status === 404 || response.status === 403) return null;
  if (data) return data;
  return null;
}

/**
 * Every story of the signed-in author, drafts included (`GET /users/me/stories`).
 * Personal data: never cached.
 */
export async function getMyStories(accessToken: string): Promise<StudioStoryListItem[]> {
  const { data } = await serverApi.GET("/api/v1/users/me/stories", {
    params: { query: { limit: 50 } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}

export async function getStudioChapters(
  accessToken: string,
  storyId: number,
): Promise<StudioChapterList[]> {
  const { data } = await serverApi.GET("/api/v1/stories/{story_id}/chapters", {
    params: { path: { story_id: storyId }, query: { limit: 100 } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}

export async function getStudioChapter(
  accessToken: string,
  storyId: number,
  chapterId: number,
): Promise<StudioChapter | null> {
  const { data } = await serverApi.GET("/api/v1/stories/{story_id}/chapters/{chapter_id}", {
    params: { path: { story_id: storyId, chapter_id: chapterId } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? null;
}

/** `GET …/autosave` answers 404 when the chapter has never been autosaved. */
export async function getAutosaveDraft(
  accessToken: string,
  storyId: number,
  chapterId: number,
): Promise<AutosaveDraft | null> {
  const { data } = await serverApi.GET(
    "/api/v1/stories/{story_id}/chapters/{chapter_id}/autosave",
    {
      params: { path: { story_id: storyId, chapter_id: chapterId } },
      headers: { authorization: `Bearer ${accessToken}` },
      cache: "no-store",
    },
  );

  const draft = data as AutosaveDraft | undefined;
  if (!draft || typeof draft.content !== "string") return null;
  return draft;
}

export async function getEarnings(accessToken: string): Promise<EarningsSummary | null> {
  const { data } = await serverApi.GET("/api/v1/authors/me/earnings", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? null;
}

export async function getPayoutRequests(accessToken: string): Promise<PayoutRequest[]> {
  const { data } = await serverApi.GET("/api/v1/authors/me/payout-requests", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}
