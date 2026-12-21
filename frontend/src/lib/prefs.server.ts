import "server-only";

import { cookies } from "next/headers";

import {
  DENSITY_COOKIE,
  THEME_COOKIE,
  parseDensity,
  parseTheme,
  type Density,
  type Theme,
} from "@/lib/prefs";

/**
 * Preferences are read on the server so the first paint already carries the right theme
 * class and density attribute — no flash of the wrong theme, no client-side script needed.
 */
export async function readTheme(): Promise<Theme> {
  const store = await cookies();
  return parseTheme(store.get(THEME_COOKIE)?.value);
}

export async function readDensity(): Promise<Density> {
  const store = await cookies();
  return parseDensity(store.get(DENSITY_COOKIE)?.value);
}
