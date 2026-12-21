"use client";

import { useCallback, useSyncExternalStore } from "react";

import { writePreferenceCookie } from "@/lib/cookies";
import { DEFAULT_DENSITY, DENSITY_COOKIE, parseDensity, type Density } from "@/lib/prefs";

const DENSITY_CHANGE_EVENT = "kuytu:density-change";

/**
 * Density lives on `<html data-density>`, which is an external store: the hook reads it,
 * writes it and notifies other switches on the page through a DOM event.
 */
function subscribe(onChange: () => void) {
  window.addEventListener(DENSITY_CHANGE_EVENT, onChange);
  return () => window.removeEventListener(DENSITY_CHANGE_EVENT, onChange);
}

function getSnapshot(): Density {
  return parseDensity(document.documentElement.dataset.density);
}

function getServerSnapshot(): Density {
  return DEFAULT_DENSITY;
}

type DensityControls = {
  density: Density;
  setDensity: (next: Density) => void;
};

export function useDensity(): DensityControls {
  const density = useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot);

  const setDensity = useCallback((next: Density) => {
    document.documentElement.dataset.density = next;
    writePreferenceCookie(DENSITY_COOKIE, next);
    window.dispatchEvent(new Event(DENSITY_CHANGE_EVENT));
  }, []);

  return { density, setDensity };
}
