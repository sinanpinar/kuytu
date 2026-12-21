import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { DensityToggle } from "@/components/layout/density-toggle";
import { ThemeToggle } from "@/components/layout/theme-toggle";
import { ColorTokens } from "@/features/dev-ui/sections/color-tokens";
import { ComponentGallery } from "@/features/dev-ui/sections/component-gallery";
import { OverlayGallery } from "@/features/dev-ui/sections/overlay-gallery";
import { StateExamples } from "@/features/dev-ui/sections/state-examples";
import { TypeScale } from "@/features/dev-ui/sections/type-scale";
import { WidgetGallery } from "@/features/dev-ui/sections/widget-gallery";
import { isDevelopment } from "@/lib/env";
import { t } from "@/lib/i18n";

export const metadata: Metadata = {
  title: t("devUi.title"),
  description: t("devUi.description"),
  robots: { index: false, follow: false },
};

/**
 * Design-system gallery. The `isDevelopment` guard runs during rendering, so a production
 * build renders this route as a 404 instead of shipping a reference screen to users.
 */
export default function DevUiPage() {
  if (!isDevelopment) {
    notFound();
  }

  return (
    <div className="mx-auto flex w-full max-w-7xl flex-col gap-(--density-section) px-4 py-(--density-section) sm:px-6 lg:px-8">
      <header className="flex flex-col gap-(--density-stack)">
        <h1 className="font-heading text-2xl font-semibold tracking-tight">{t("devUi.title")}</h1>
        <p className="max-w-2xl text-sm leading-relaxed text-muted-foreground">
          {t("devUi.description")}
        </p>
        <div className="flex flex-wrap items-center gap-(--density-gap) rounded-lg border border-border bg-card p-3">
          <span className="text-xs text-muted-foreground">{t("theme.label")}</span>
          <ThemeToggle />
          <span className="text-xs text-muted-foreground">{t("density.label")}</span>
          <DensityToggle />
          <span className="ml-auto text-xs text-muted-foreground">{t("devUi.switchesHint")}</span>
        </div>
      </header>

      <ColorTokens />
      <TypeScale />
      <ComponentGallery />
      <WidgetGallery />
      <OverlayGallery />
      <StateExamples />
    </div>
  );
}
