"use client";

import { useSyncExternalStore } from "react";

/** Nothing external changes this value: the snapshot flips once, after hydration. */
function subscribe() {
  return () => {};
}

/**
 * True only after hydration. Client-only state (a theme read from localStorage, an attribute
 * read from <html>) renders as "unknown" on the server, which keeps hydration consistent.
 */
export function useMounted(): boolean {
  return useSyncExternalStore(
    subscribe,
    () => true,
    () => false,
  );
}
