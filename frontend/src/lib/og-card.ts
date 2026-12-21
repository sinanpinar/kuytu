import { t } from "@/lib/i18n";

/** The size both platforms crop from; shared by every generated card. */
export const OG_IMAGE_SIZE = { width: 1200, height: 630 };

/** Alt text for the site card, used by the metadata and by the fallback image. */
export const SITE_OG_ALT = `${t("app.name")} — ${t("app.tagline")}`;
