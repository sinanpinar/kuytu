"use client";

import { useTheme } from "next-themes";
import { BookOpenIcon, MoonIcon, SunIcon } from "lucide-react";

import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { useMounted } from "@/hooks/use-mounted";
import { writePreferenceCookie } from "@/lib/cookies";
import { t } from "@/lib/i18n";
import { THEME_COOKIE, THEMES, isTheme } from "@/lib/prefs";

const THEME_ICONS = { dark: MoonIcon, light: SunIcon, sepia: BookOpenIcon } as const;
const THEME_LABELS = { dark: "theme.dark", light: "theme.light", sepia: "theme.sepia" } as const;

/**
 * Theme switch for pointer-width screens. next-themes keeps the class on <html> in sync;
 * the cookie is what lets the server paint the same theme on the next request.
 */
export function ThemeToggle() {
  const { theme, setTheme } = useTheme();
  const mounted = useMounted();

  // Before mount the server-rendered class is authoritative; showing no selection avoids a
  // hydration mismatch without hiding the control.
  const active: string[] = mounted && isTheme(theme) ? [theme] : [];

  function handleChange(next: string[]) {
    const value = next[0];
    if (!isTheme(value)) return;

    setTheme(value);
    writePreferenceCookie(THEME_COOKIE, value);
  }

  return (
    <ToggleGroup
      aria-label={t("theme.label")}
      size="sm"
      variant="outline"
      value={active}
      onValueChange={handleChange}
    >
      {THEMES.map((name) => {
        const Icon = THEME_ICONS[name];
        return (
          <ToggleGroupItem
            key={name}
            value={name}
            aria-label={t(THEME_LABELS[name])}
            title={t(THEME_LABELS[name])}
          >
            <Icon aria-hidden="true" className="size-4" />
          </ToggleGroupItem>
        );
      })}
    </ToggleGroup>
  );
}
