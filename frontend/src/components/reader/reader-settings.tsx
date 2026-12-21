"use client";

import { SettingsIcon } from "lucide-react";
import { useEffect } from "react";

import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet";
import { Slider } from "@/components/ui/slider";
import { useReaderPrefs } from "@/hooks/use-reader-prefs";
import { t } from "@/lib/i18n";
import { READER_LIMITS } from "@/lib/storage/reader-prefs";

/** Applies the saved typography to the article and lets the reader change it live. */
export function ReaderSettings() {
  const { prefs, update, reset } = useReaderPrefs();

  useEffect(() => {
    const article = document.getElementById("reader-article");
    if (!article) return;

    article.style.setProperty("--reader-font-size", `${prefs.fontSize}px`);
    article.style.setProperty("--reader-line-height", String(prefs.lineHeight));
    article.style.setProperty("--reader-measure", `${prefs.width}ch`);
    article.style.fontFamily =
      prefs.fontFamily === "sans" ? "var(--font-sans)" : "var(--font-serif)";
  }, [prefs]);

  return (
    <Sheet>
      <SheetTrigger
        className="inline-flex h-8 items-center gap-1.5 rounded-full border border-border px-3 text-sm"
        aria-label={t("reader.settings")}
      >
        <SettingsIcon aria-hidden="true" className="size-4" />
        <span className="hidden sm:inline">{t("reader.settings")}</span>
      </SheetTrigger>
      <SheetContent side="right" className="w-full sm:max-w-sm">
        <SheetHeader>
          <SheetTitle>{t("reader.settings")}</SheetTitle>
          <SheetDescription>{t("reader.progressLabel")}</SheetDescription>
        </SheetHeader>

        <div className="flex flex-col gap-6 px-4 pb-6">
          <div className="flex flex-col gap-2">
            <Label>{t("reader.fontSize")}</Label>
            <Slider
              value={[prefs.fontSize]}
              min={READER_LIMITS.fontSize.min}
              max={READER_LIMITS.fontSize.max}
              step={READER_LIMITS.fontSize.step}
              onValueChange={(value) => {
                const next = Array.isArray(value) ? value[0] : value;
                if (typeof next === "number") update({ fontSize: next });
              }}
              aria-label={t("reader.fontSize")}
            />
            <span className="font-mono text-xs text-muted-foreground">{prefs.fontSize}px</span>
          </div>

          <div className="flex flex-col gap-2">
            <Label>{t("reader.lineHeight")}</Label>
            <Slider
              value={[prefs.lineHeight]}
              min={READER_LIMITS.lineHeight.min}
              max={READER_LIMITS.lineHeight.max}
              step={READER_LIMITS.lineHeight.step}
              onValueChange={(value) => {
                const next = Array.isArray(value) ? value[0] : value;
                if (typeof next === "number") update({ lineHeight: next });
              }}
              aria-label={t("reader.lineHeight")}
            />
            <span className="font-mono text-xs text-muted-foreground">{prefs.lineHeight}</span>
          </div>

          <div className="flex flex-col gap-2">
            <Label>{t("reader.measure")}</Label>
            <Slider
              value={[prefs.width]}
              min={READER_LIMITS.width.min}
              max={READER_LIMITS.width.max}
              step={READER_LIMITS.width.step}
              onValueChange={(value) => {
                const next = Array.isArray(value) ? value[0] : value;
                if (typeof next === "number") update({ width: next });
              }}
              aria-label={t("reader.measure")}
            />
            <span className="font-mono text-xs text-muted-foreground">{prefs.width}ch</span>
          </div>

          <div className="flex flex-col gap-2">
            <Label>{t("reader.fontFamily")}</Label>
            <RadioGroup
              value={prefs.fontFamily}
              onValueChange={(value) => update({ fontFamily: value === "sans" ? "sans" : "serif" })}
              className="flex gap-4"
            >
              <span className="flex items-center gap-2 text-sm">
                <RadioGroupItem value="serif" id="reader-font-serif" />
                <Label htmlFor="reader-font-serif" className="font-serif font-normal">
                  {t("reader.fontSerif")}
                </Label>
              </span>
              <span className="flex items-center gap-2 text-sm">
                <RadioGroupItem value="sans" id="reader-font-sans" />
                <Label htmlFor="reader-font-sans" className="font-sans font-normal">
                  {t("reader.fontSans")}
                </Label>
              </span>
            </RadioGroup>
          </div>

          <Button
            variant="ghost"
            size="sm"
            className="w-fit"
            onClick={() => {
              reset();
            }}
          >
            {t("reader.reset")}
          </Button>
        </div>
      </SheetContent>
    </Sheet>
  );
}
