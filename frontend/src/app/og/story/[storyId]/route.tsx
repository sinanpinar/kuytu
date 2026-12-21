import { ImageResponse } from "next/og";

import { getStory } from "@/lib/api/catalog";
import { formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { OG_IMAGE_SIZE, SITE_OG_ALT } from "@/lib/og-card";

type Context = { params: Promise<{ storyId: string }> };

/**
 * Story card, served at `/og/story/{id}` and referenced by the story page's metadata.
 *
 * It shows the title, the first category, the length and the brand — never a line of the story.
 * A preview that follows a shared link must be safe to open in any chat, and a text-first platform
 * has nothing to show but its own description.
 *
 * Unknown ids still answer an image (the site card) instead of a 404: a stale share link shows a
 * preview rather than a broken card.
 */
export async function GET(_request: Request, { params }: Context) {
  const { storyId } = await params;
  const id = Number.parseInt(storyId, 10);
  const story = Number.isFinite(id) && id > 0 ? await getStory(id) : null;

  if (!story) {
    return new ImageResponse(
      <div
        style={{
          display: "flex",
          width: "100%",
          height: "100%",
          alignItems: "center",
          justifyContent: "center",
          backgroundColor: "#160f10",
          color: "#f4ecea",
          fontSize: 64,
        }}
      >
        {SITE_OG_ALT}
      </div>,
      OG_IMAGE_SIZE,
    );
  }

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
      <div
        style={{ display: "flex", gap: 16, alignItems: "center", fontSize: 28, color: "#e3a3a6" }}
      >
        <span>{t("app.name")}</span>
        <span>·</span>
        <span>{story.categories?.[0]?.name ?? t("nav.stories")}</span>
      </div>

      <div style={{ display: "flex", fontSize: 64, lineHeight: 1.15 }}>{story.title}</div>

      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          fontSize: 26,
          color: "#c7b6b4",
        }}
      >
        <span>{`${formatNumber(story.word_count)} words`}</span>
        <span>{t("app.name")}</span>
      </div>
    </div>,
    OG_IMAGE_SIZE,
  );
}
