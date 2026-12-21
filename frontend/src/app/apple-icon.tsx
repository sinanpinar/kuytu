import { ImageResponse } from "next/og";

import { brandIconMark } from "@/lib/brand-icon";

/**
 * The 180×180 `apple-touch-icon`: what iOS uses for a home-screen shortcut and what Safari shows
 * in a pinned tab. Same mark, different raster size.
 */
export const size = { width: 180, height: 180 };
export const contentType = "image/png";

export default function AppleIcon() {
  return new ImageResponse(brandIconMark(size.width), { ...size });
}
