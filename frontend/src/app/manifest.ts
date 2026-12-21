import type { MetadataRoute } from "next";

import { t } from "@/lib/i18n";

/**
 * `manifest.webmanifest` — the install/identity descriptor.
 *
 * It carries no session or catalogue data, so it is static and cached like any other metadata
 * route. The icons are the generated routes (`app/icon.tsx`, `app/apple-icon.tsx`) rather than
 * files under `public/`: one palette, no binary to drift.
 *
 * `theme_color` and `background_color` match the Open Graph card, so a shortcut on a phone and a
 * link preview in a chat look like the same site.
 */
export default function manifest(): MetadataRoute.Manifest {
  return {
    name: `${t("app.name")} — ${t("app.tagline")}`,
    short_name: t("app.name"),
    description: t("app.description"),
    id: "/",
    start_url: "/",
    scope: "/",
    display: "standalone",
    dir: "ltr",
    lang: "en",
    background_color: "#160f10",
    theme_color: "#160f10",
    icons: [
      { src: "/icon", type: "image/png", sizes: "512x512", purpose: "any" },
      { src: "/apple-icon", type: "image/png", sizes: "180x180" },
    ],
  };
}
