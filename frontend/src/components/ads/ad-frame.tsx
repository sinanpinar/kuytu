import type { ReactNode } from "react";

import { t } from "@/lib/i18n";

/**
 * The card every ad slot lives in.
 *
 * Three surfaces render an ad (home, story detail, chapter reader) and they must look like the same
 * product, so the shell lives in one place and only the content varies.
 *
 * Why a labelled, bordered card rather than a bare frame:
 *
 * - **A bare 300×250 rectangle glued to the corner of a 768 px column reads as a glitch.** The
 *   surrounding card is what makes it look placed rather than dropped there.
 * - **The label is not decoration.** DSA (EU 2022/2065, art. 26) requires that a reader can tell
 *   commercial content from editorial content, and the network's own transparency dialog is inside
 *   a frame the reader has to guess at. One word above the frame settles it.
 * - **`w-fit` + `max-w-full`**: the card hugs the creative's width instead of stretching to the
 *   column, and can never overflow a narrow viewport.
 *
 * The provider name rides on `data-ad-network` so a spec or a browser can tell which network filled
 * the slot without parsing the frame's URL.
 */
export function AdFrame({
  placement,
  provider,
  className,
  children,
}: {
  placement: string;
  provider?: string;
  className?: string;
  children: ReactNode;
}) {
  return (
    <aside
      aria-label={t("ads.label")}
      data-ad-placement={placement}
      {...(provider ? { "data-ad-network": provider } : {})}
      className={[
        "flex w-fit max-w-full flex-col gap-2 rounded-xl border border-border/60 bg-muted/20 p-3",
        className,
      ]
        .filter(Boolean)
        .join(" ")}
    >
      <span className="text-[10px] font-medium tracking-wider text-muted-foreground uppercase">
        {t("ads.label")}
      </span>
      {children}
    </aside>
  );
}
