"use client";

import { useCallback, useSyncExternalStore } from "react";

import {
  DEFAULT_READER_PREFS,
  READER_PREFS_KEY,
  parseReaderPrefs,
  saveReaderPrefs,
  type ReaderPrefs,
} from "@/lib/storage/reader-prefs";

const READER_PREFS_EVENT = "kuytu:reader-prefs-change";

/**
 * `localStorage` is an external store, so prefs are read through `useSyncExternalStore`. The
 * snapshot is cached by raw value: React compares results by identity on every read.
 */
function subscribe(onChange: () => void) {
  window.addEventListener(READER_PREFS_EVENT, onChange);
  window.addEventListener("storage", onChange);
  return () => {
    window.removeEventListener(READER_PREFS_EVENT, onChange);
    window.removeEventListener("storage", onChange);
  };
}

let cachedRaw: string | null = null;
let cachedPrefs: ReaderPrefs = DEFAULT_READER_PREFS;

function getSnapshot(): ReaderPrefs {
  const raw = window.localStorage.getItem(READER_PREFS_KEY);
  if (raw !== cachedRaw) {
    cachedRaw = raw;
    cachedPrefs = parseReaderPrefs(raw);
  }
  return cachedPrefs;
}

function getServerSnapshot(): ReaderPrefs {
  return DEFAULT_READER_PREFS;
}

export function useReaderPrefs(): {
  prefs: ReaderPrefs;
  update: (patch: Partial<ReaderPrefs>) => void;
  reset: () => void;
} {
  const prefs = useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot);

  const update = useCallback((patch: Partial<ReaderPrefs>) => {
    saveReaderPrefs({ ...getSnapshot(), ...patch });
    window.dispatchEvent(new Event(READER_PREFS_EVENT));
  }, []);

  const reset = useCallback(() => {
    saveReaderPrefs(DEFAULT_READER_PREFS);
    window.dispatchEvent(new Event(READER_PREFS_EVENT));
  }, []);

  return { prefs, update, reset };
}
