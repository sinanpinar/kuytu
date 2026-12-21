import { ImageResponse } from "next/og";

import { t } from "@/lib/i18n";
import { OG_IMAGE_SIZE } from "@/lib/og-card";

/**
 * Site-wide share card, served at `/og/site`.
 *
 * Text only, on the platform's own background: no story text, no cover art and no reader content
 * ever reaches a preview, which keeps a shared link clean in any chat.
 *
 * Why a route handler rather than the `opengraph-image` file convention: the convention only
 * applies when a segment's metadata does not define `openGraph`, and every public page here sets
 * title/description per route — so the generated file image was silently dropped and the tags were
 * missing entirely. An explicit route is referenced from `pageMetadata` by path, which is
 * verifiable in the served HTML.
 *
 * Satori supports flexbox only, and every element with more than one child states it explicitly.
 */
export function GET() {
  return new ImageResponse(
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        justifyContent: "space-between",
        width: "100%",
        height: "100%",
        backgroundColor: "#160f10",
        color: "#f4ecea",
        padding: 64,
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 16, fontSize: 30 }}>
        <span style={{ color: "#e3a3a6", letterSpacing: 1 }}>{t("app.name")}</span>
        <span style={{ color: "#6f5c5a" }}>·</span>
        <span style={{ color: "#c7b6b4" }}>{t("app.tagline")}</span>
      </div>

      <div style={{ display: "flex", flexDirection: "column", gap: 24 }}>
        <div style={{ display: "flex", fontSize: 72, lineHeight: 1.1, maxWidth: 960 }}>
          {t("footer.tagline")}
        </div>
        <div style={{ display: "flex", fontSize: 30, color: "#9d8a88" }}>
          {`${t("nav.stories")} · ${t("story.chaptersTitle")} · ${t("nav.library")}`}
        </div>
      </div>

      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          fontSize: 28,
          color: "#c7b6b4",
        }}
      >
        <span>{t("footer.madeBy")}</span>
      </div>
    </div>,
    OG_IMAGE_SIZE,
  );
}
