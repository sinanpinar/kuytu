"use client";

import { useEffect } from "react";

import { useStudioHistory } from "@/hooks/use-studio-history";

/** Records that this author opened the story in the studio (the only "story list" we have). */
export function StudioRecorder({
  storyId,
  title,
  status,
}: {
  storyId: number;
  title: string;
  status: string;
}) {
  const { remember } = useStudioHistory();

  useEffect(() => {
    remember({ storyId, title, status, updatedAt: new Date().toISOString() });
  }, [storyId, title, status, remember]);

  return null;
}
