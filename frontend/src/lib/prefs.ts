/**
 * Theme and density preferences. The values double as cookie values and as the CSS hooks:
 * the theme becomes a class on <html> ("dark" is also the default), the density becomes
 * the `data-density` attribute. Server and client both read this module, so it stays free
 * of `next/headers` and DOM access.
 */
export const THEMES = ["dark", "light", "sepia"] as const;
export type Theme = (typeof THEMES)[number];
export const DEFAULT_THEME: Theme = "dark";

export const DENSITIES = ["compact", "comfortable"] as const;
export type Density = (typeof DENSITIES)[number];
export const DEFAULT_DENSITY: Density = "compact";

export const THEME_COOKIE = "kuytu_theme";
export const DENSITY_COOKIE = "kuytu_density";

/** One year: the preference should outlive a browsing session but stay refreshed. */
export const PREF_COOKIE_MAX_AGE = 60 * 60 * 24 * 365;

export function isTheme(value: unknown): value is Theme {
  return typeof value === "string" && (THEMES as readonly string[]).includes(value);
}

export function isDensity(value: unknown): value is Density {
  return typeof value === "string" && (DENSITIES as readonly string[]).includes(value);
}

/** Unknown or missing cookie values fall back to the product defaults (dark, compact). */
export function parseTheme(value: unknown): Theme {
  return isTheme(value) ? value : DEFAULT_THEME;
}

export function parseDensity(value: unknown): Density {
  return isDensity(value) ? value : DEFAULT_DENSITY;
}

/** The class list appended to <html> for a theme; dark stays a plain class name. */
export function themeClassName(theme: Theme): string {
  return theme;
}
