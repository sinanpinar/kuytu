"use client";

import { AlignJustifyIcon, Rows4Icon } from "lucide-react";

import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { useDensity } from "@/hooks/use-density";
import { t } from "@/lib/i18n";
import { DENSITIES, type Density } from "@/lib/prefs";

const DENSITY_ICONS = { compact: AlignJustifyIcon, comfortable: Rows4Icon } as const;
const DENSITY_LABELS = { compact: "density.compact", comfortable: "density.comfortable" } as const;

/** Density switch: rewrites `data-density` on <html>, which drives the spacing tokens. */
export function DensityToggle() {
  const { density, setDensity } = useDensity();

  function handleChange(next: string[]) {
    const value = next[0];
    if (value === "compact" || value === "comfortable") {
      setDensity(value satisfies Density);
    }
  }

  return (
    <ToggleGroup
      aria-label={t("density.label")}
      size="sm"
      variant="outline"
      value={[density]}
      onValueChange={handleChange}
    >
      {DENSITIES.map((name) => {
        const Icon = DENSITY_ICONS[name];
        return (
          <ToggleGroupItem
            key={name}
            value={name}
            aria-label={t(DENSITY_LABELS[name])}
            title={t(DENSITY_LABELS[name])}
          >
            <Icon aria-hidden="true" className="size-4" />
          </ToggleGroupItem>
        );
      })}
    </ToggleGroup>
  );
}
