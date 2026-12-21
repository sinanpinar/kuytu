"use client";

import { useCallback, useSyncExternalStore } from "react";

import {
  STUDIO_HISTORY_KEY,
  loadStudioHistory,
  rememberStudioEntry,
  type StudioEntry,
} from "@/lib/storage/studio-history";

const HISTORY_EVENT = "kuytu:studio-history-change";

function subscribe(onChange: () => void) {
  window.addEventListener(HISTORY_EVENT, onChange);
  window.addEventListener("storage", onChange);
  return () => {
    window.removeEventListener(HISTORY_EVENT, onChange);
    window.removeEventListener("storage", onChange);
  };
}

let cachedRaw: string | null = null;
let cachedEntries: StudioEntry[] = [];

function getSnapshot(): StudioEntry[] {
  const raw = window.localStorage.getItem(STUDIO_HISTORY_KEY);
  if (raw !== cachedRaw) {
    cachedRaw = raw;
    cachedEntries = loadStudioHistory();
  }
  return cachedEntries;
}

const EMPTY: StudioEntry[] = [];

/** Reads the local studio history; the snapshot is cached so React sees a stable identity. */
export function useStudioHistory(): {
  entries: StudioEntry[];
  remember: (entry: StudioEntry) => void;
} {
  const entries = useSyncExternalStore(subscribe, getSnapshot, () => EMPTY);

  const remember = useCallback((entry: StudioEntry) => {
    rememberStudioEntry(entry);
    window.dispatchEvent(new Event(HISTORY_EVENT));
  }, []);

  return { entries, remember };
}
