import { ImageResponse } from "next/og";

import { brandIconMark } from "@/lib/brand-icon";

/**
 * The 512×512 app icon, generated instead of uploaded.
 *
 * A `manifest.webmanifest` without an icon of this size is rejected as an installable app by most
 * browsers, and the same image is what the `Organization` node advertises as its logo. Generating
 * it here means there is no binary to keep in sync with the palette.
 */
export const size = { width: 512, height: 512 };
export const contentType = "image/png";

export default function Icon() {
  return new ImageResponse(brandIconMark(size.width), { ...size });
}
