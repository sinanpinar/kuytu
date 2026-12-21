import "server-only";

import { serverApi } from "@/lib/api/server";
import type { components } from "@/lib/api/types";

export type AiStoryConfig = components["schemas"]["AiConfigDto"];
export type AiStoryJob = components["schemas"]["AiJobDto"];
export type AiPrice = components["schemas"]["AiPriceDto"];
export type AiAdminJob = components["schemas"]["AiAdminJobDto"];
export type AiSettings = components["schemas"]["AiSettingsDto"];

export async function getAiStoryConfig(accessToken: string): Promise<AiStoryConfig | null> {
  const { data } = await serverApi.GET("/api/v1/ai-stories/config", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });
  return data ?? null;
}

export async function getAiStoryJobs(accessToken: string): Promise<AiStoryJob[]> {
  const { data } = await serverApi.GET("/api/v1/ai-stories/jobs", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });
  return data ?? [];
}

export async function getAdminAiPrices(accessToken: string): Promise<AiPrice[]> {
  const { data } = await serverApi.GET("/api/v1/admin/ai-stories/prices", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });
  return data ?? [];
}

export async function getAdminAiSettings(accessToken: string): Promise<AiSettings | null> {
  const { data } = await serverApi.GET("/api/v1/admin/ai-stories/settings", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });
  return data ?? null;
}

export async function getAdminAiJobs(accessToken: string): Promise<AiAdminJob[]> {
  const { data } = await serverApi.GET("/api/v1/admin/ai-stories/jobs", {
    headers: { authorization: `Bearer ${accessToken}` },
    cache: "no-store",
  });
  return data ?? [];
}
