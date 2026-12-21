"use client";

import { useQueryClient } from "@tanstack/react-query";

/**
 * One key prefix for everything notification-shaped. The header badge, the popover feed and the
 * account page all invalidate the same prefix, so a "mark as read" anywhere updates the badge
 * immediately instead of waiting for the next poll.
 */
export const NOTIFICATIONS_QUERY_KEY = ["notifications"] as const;

export const FEED_QUERY_KEY = [...NOTIFICATIONS_QUERY_KEY, "feed"] as const;
export const UNREAD_QUERY_KEY = [...NOTIFICATIONS_QUERY_KEY, "unread"] as const;

export function useInvalidateNotifications(): () => Promise<void> {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: NOTIFICATIONS_QUERY_KEY });
}
