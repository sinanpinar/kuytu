import { Figtree, Geist_Mono, Literata } from "next/font/google";

/**
 * Figtree carries the interface, Literata carries long-form reading. Both load `latin-ext`
 * as well as `latin`: story text may be written in another Latin-script language, and those
 * pages must render their characters without falling back to a system font.
 */
export const sans = Figtree({
  variable: "--font-figtree",
  subsets: ["latin", "latin-ext"],
  display: "swap",
});

export const serif = Literata({
  variable: "--font-literata",
  subsets: ["latin", "latin-ext"],
  display: "swap",
});

/** Monospace is only used for identifiers in staff and checkout screens, never on an indexed page,
 * so it is kept out of the preload list: it is fetched when a client component needs it. */
export const mono = Geist_Mono({
  variable: "--font-geist-mono",
  subsets: ["latin"],
  display: "swap",
  preload: false,
});

export const fontVariables = `${sans.variable} ${serif.variable} ${mono.variable}`;
