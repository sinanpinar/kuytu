"use client";

import { ThemeProvider as NextThemesProvider } from "next-themes";

import { DEFAULT_THEME, THEME_COOKIE, THEMES } from "@/lib/prefs";

type Props = {
  children: React.ReactNode;
  /** Theme the server already rendered, taken from the `kuytu_theme` cookie. */
  defaultTheme?: string;
  /** CSP nonce so the inline no-flash script next-themes injects is allowed (ADR-04). */
  nonce?: string;
};

/**
 * Thin wrapper over next-themes. `enableSystem` is off because the product default is dark
 * and sepia is a deliberate choice; the cookie written by the switcher keeps SSR in sync.
 */
export function ThemeProvider({ children, defaultTheme = DEFAULT_THEME, nonce }: Props) {
  return (
    <NextThemesProvider
      attribute="class"
      defaultTheme={defaultTheme}
      enableSystem={false}
      enableColorScheme={false}
      disableTransitionOnChange
      themes={[...THEMES]}
      storageKey={THEME_COOKIE}
      nonce={nonce}
    >
      {children}
    </NextThemesProvider>
  );
}
