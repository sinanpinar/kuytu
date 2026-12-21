"use client";

import { useTheme } from "next-themes";
import { PaletteIcon, Rows4Icon, SettingsIcon } from "lucide-react";

import { buttonVariants } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useDensity } from "@/hooks/use-density";
import { useMounted } from "@/hooks/use-mounted";
import { writePreferenceCookie } from "@/lib/cookies";
import { t } from "@/lib/i18n";
import { DENSITIES, THEMES, THEME_COOKIE, isTheme, type Density } from "@/lib/prefs";

const THEME_LABELS = { dark: "theme.dark", light: "theme.light", sepia: "theme.sepia" } as const;
const DENSITY_LABELS = { compact: "density.compact", comfortable: "density.comfortable" } as const;

/**
 * One settings control for every width: appearance and density each show their current value
 * and open a submenu, so the header carries a single button instead of two toggle groups.
 * Theme writes the cookie next-themes cannot persist by itself; density does the same through
 * its hook.
 */
export function SettingsMenu() {
  const { theme, setTheme } = useTheme();
  const { density, setDensity } = useDensity();
  const mounted = useMounted();

  // Before mount the server-rendered theme class is authoritative; showing no value avoids a
  // hydration mismatch while keeping the menu usable.
  const activeTheme = mounted && isTheme(theme) ? theme : null;

  function chooseTheme(value: string) {
    if (!isTheme(value)) return;
    setTheme(value);
    writePreferenceCookie(THEME_COOKIE, value);
  }

  function chooseDensity(value: string) {
    if (value === "compact" || value === "comfortable") {
      setDensity(value satisfies Density);
    }
  }

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        className={buttonVariants({ variant: "outline", size: "icon-sm" })}
        aria-label={t("shell.settings")}
      >
        <SettingsIcon aria-hidden="true" className="size-4" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-64">
        <DropdownMenuSub>
          <DropdownMenuSubTrigger>
            <PaletteIcon aria-hidden="true" className="size-4" />
            <span className="truncate">
              {t("settings.appearance")}
              {activeTheme ? `: ${t(THEME_LABELS[activeTheme])}` : null}
            </span>
          </DropdownMenuSubTrigger>
          <DropdownMenuSubContent className="w-40">
            <DropdownMenuRadioGroup value={activeTheme ?? undefined} onValueChange={chooseTheme}>
              {THEMES.map((name) => (
                <DropdownMenuRadioItem key={name} value={name}>
                  {t(THEME_LABELS[name])}
                </DropdownMenuRadioItem>
              ))}
            </DropdownMenuRadioGroup>
          </DropdownMenuSubContent>
        </DropdownMenuSub>

        <DropdownMenuSub>
          <DropdownMenuSubTrigger>
            <Rows4Icon aria-hidden="true" className="size-4" />
            <span className="truncate">
              {t("settings.density")}: {t(DENSITY_LABELS[density])}
            </span>
          </DropdownMenuSubTrigger>
          <DropdownMenuSubContent className="w-40">
            <DropdownMenuRadioGroup value={density} onValueChange={chooseDensity}>
              {DENSITIES.map((name) => (
                <DropdownMenuRadioItem key={name} value={name}>
                  {t(DENSITY_LABELS[name])}
                </DropdownMenuRadioItem>
              ))}
            </DropdownMenuRadioGroup>
          </DropdownMenuSubContent>
        </DropdownMenuSub>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
