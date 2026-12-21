import "server-only";

import { serverApi } from "@/lib/api/server";
import type { components } from "@/lib/api/types";

export type ModerationQueueItem = components["schemas"]["QueueItemDto"];
export type AuthorHistory = components["schemas"]["AuthorHistory"];
export type AuthorDeclaration = components["schemas"]["AuthorDeclaration"];
export type BannedTermHit = components["schemas"]["BannedTermHit"];
/** One report row. `ReportCaseDto.report` is a raw object on the wire; this is its shape. */
export type ReportRecord = components["schemas"]["ReportDto"];
/** `PATCH /reports/{kind}/{id}` — the triage fields a moderator may change. */
export type ReportUpdate = components["schemas"]["ReportUpdate"];
export type ModerationQueuePage = components["schemas"]["QueuePageDto"];
export type StoryContext = components["schemas"]["StoryContextDto"];
export type ChapterContext = components["schemas"]["ChapterContextDto"];
export type ReportCase = components["schemas"]["ReportCaseDto"];
export type ReviewRecord = components["schemas"]["ReviewDto"];
export type CaseNote = components["schemas"]["NoteDto"];
export type ContentReport = components["schemas"]["ReportDto"];
export type CopyrightReport = components["schemas"]["ReportDto"];
export type ErrorReport = components["schemas"]["ReportDto"];
export type BannedTerm = components["schemas"]["BannedTermDto"];

export type QueueFilters = {
  targetType?: "story" | "chapter" | "report" | "all";
  aiStatus?: string;
  priority?: string;
  assignedTo?: string;
  /** Narrow an error report list to one chapter (its polymorphic target). */
  chapterId?: number;
  sort?: string;
};

/**
 * One page of reports plus the number the same filters match (ADR-114).
 *
 * The body stays a plain array because that is the frozen contract, so the count arrives in
 * `X-Total-Count`; `null` means the header was absent and the page must not claim a total.
 */
export type ReportPage<T> = { reports: T[]; total: number | null };

function reportTotal(response: Response): number | null {
  const header = response.headers.get("x-total-count");
  const parsed = header === null ? Number.NaN : Number.parseInt(header, 10);
  return Number.isFinite(parsed) ? parsed : null;
}

/** Moderator reads are personal (role checks upstream) and therefore never cached. */
export async function getModerationQueue(
  accessToken: string,
  skip = 0,
  limit = 20,
): Promise<ModerationQueueItem[]> {
  const { data } = await serverApi.GET("/api/v1/moderation/queue", {
    params: { query: { skip, limit } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return Array.isArray(data) ? data : (data?.items ?? []);
}

export async function getModerationQueuePage(
  accessToken: string,
  filters: QueueFilters,
  skip = 0,
  limit = 20,
): Promise<ModerationQueuePage> {
  const { data } = await serverApi.GET("/api/v1/moderation/queue", {
    params: {
      query: {
        skip,
        limit,
        target_type: filters.targetType ?? "story",
        ai_status: filters.aiStatus,
        priority: filters.priority,
        assigned_to: filters.assignedTo,
        sort: filters.sort ?? "oldest",
        include_counts: true,
      },
    },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data && !Array.isArray(data)
    ? data
    : {
        counts: {
          needs_human: 0,
          auto_decided: 0,
          errors: 0,
          unreviewed: 0,
          human_resolved: 0,
          all: 0,
        },
        items: [],
        total: 0,
      };
}

export async function getStoryContext(
  accessToken: string,
  storyId: number,
): Promise<StoryContext | null> {
  const { data } = await serverApi.GET("/api/v1/moderation/queue/{story_id}/context", {
    params: { path: { story_id: storyId } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? null;
}

export async function getChapterContext(
  accessToken: string,
  chapterId: number,
): Promise<ChapterContext | null> {
  const { data } = await serverApi.GET("/api/v1/moderation/chapters/{chapter_id}/context", {
    params: { path: { chapter_id: chapterId } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? null;
}

export async function getReportCase(
  accessToken: string,
  kind: "content" | "copyright" | "error",
  reportId: number,
): Promise<ReportCase | null> {
  const path =
    kind === "content"
      ? "/api/v1/reports/content/{report_id}"
      : kind === "copyright"
        ? "/api/v1/reports/copyright/{report_id}"
        : "/api/v1/reports/error/{report_id}";
  const { data } = await serverApi.GET(path, {
    params: { path: { report_id: reportId } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? null;
}

export async function getContentReports(
  accessToken: string,
  status: string | undefined,
  skip = 0,
  filters: QueueFilters = {},
  limit = 50,
): Promise<ReportPage<ContentReport>> {
  const { data, response } = await serverApi.GET("/api/v1/reports/content", {
    params: {
      query: {
        status,
        skip,
        limit,
        chapter_id: filters.chapterId,
        ai_status: filters.aiStatus,
        priority: filters.priority,
        assigned_to: filters.assignedTo,
        sort: filters.sort,
      },
    },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return { reports: data ?? [], total: reportTotal(response) };
}

export async function getCopyrightReports(
  accessToken: string,
  status: string | undefined,
  skip = 0,
  filters: QueueFilters = {},
  limit = 50,
): Promise<ReportPage<CopyrightReport>> {
  const { data, response } = await serverApi.GET("/api/v1/reports/copyright", {
    params: {
      query: {
        status,
        skip,
        limit,
        chapter_id: filters.chapterId,
        ai_status: filters.aiStatus,
        priority: filters.priority,
        assigned_to: filters.assignedTo,
        sort: filters.sort,
      },
    },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return { reports: data ?? [], total: reportTotal(response) };
}

export async function getErrorReports(
  accessToken: string,
  status: string | undefined,
  skip = 0,
  filters: QueueFilters = {},
  limit = 50,
): Promise<ReportPage<ErrorReport>> {
  const { data, response } = await serverApi.GET("/api/v1/reports/error", {
    params: {
      query: {
        status,
        skip,
        limit,
        chapter_id: filters.chapterId,
        ai_status: filters.aiStatus,
        priority: filters.priority,
        assigned_to: filters.assignedTo,
        sort: filters.sort,
      },
    },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return { reports: data ?? [], total: reportTotal(response) };
}

export async function getUserProposals(accessToken: string, userId: number): Promise<CaseNote[]> {
  const { data } = await serverApi.GET("/api/v1/moderation/notes", {
    params: { query: { target_type: "user", target_id: userId, kind: "sanction_proposal" } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  return data ?? [];
}

/** One page of banned terms plus the number the table holds (ADR-116). */
export type BannedTermsPage = {
  terms: BannedTerm[];
  total: number | null;
};

export async function getBannedTerms(
  accessToken: string,
  query: { skip?: number; limit?: number } = {},
): Promise<BannedTermsPage> {
  const { data, response } = await serverApi.GET("/api/v1/admin/banned-terms", {
    params: { query: { skip: query.skip ?? 0, limit: query.limit ?? 100 } },
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });

  const header = response.headers.get("x-total-count");
  const parsed = header === null ? Number.NaN : Number.parseInt(header, 10);
  return { terms: data ?? [], total: Number.isFinite(parsed) ? parsed : null };
}
