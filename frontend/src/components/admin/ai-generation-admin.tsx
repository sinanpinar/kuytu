"use client";

import { useState } from "react";
import { toast } from "sonner";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { components } from "@/lib/api/types";
import { formatCoins } from "@/lib/format";
import { t } from "@/lib/i18n";

type Price = components["schemas"]["AiPriceDto"];
type Settings = components["schemas"]["AiSettingsDto"];
type Job = components["schemas"]["AiAdminJobDto"];

export function AiGenerationAdmin({
  initialPrices,
  initialSettings,
  initialJobs,
}: {
  initialPrices: Price[];
  initialSettings: Settings;
  initialJobs: Job[];
}) {
  const [prices, setPrices] = useState(initialPrices);
  const [settings, setSettings] = useState(initialSettings);
  const [jobs, setJobs] = useState(initialJobs);
  const [saving, setSaving] = useState<"prices" | "settings" | null>(null);

  async function savePrices() {
    setSaving("prices");
    const { data, error, response } = await browserApi.PATCH("/api/v1/admin/ai-stories/prices", {
      body: {
        prices: prices.map((price) => ({
          word_count: price.word_count,
          coins_per_chapter: price.coins_per_chapter,
          is_active: price.is_active,
        })),
      },
    });
    if (!data) {
      toast.error(mutationFailure(response, error).message);
    } else {
      setPrices(data);
      toast.success(t("aiStory.saved"));
    }
    setSaving(null);
  }

  async function saveSettings() {
    setSaving("settings");
    const { data, error, response } = await browserApi.PATCH("/api/v1/admin/ai-stories/settings", {
      body: {
        enabled: settings.enabled,
        test_mode: settings.test_mode,
        min_chapters: settings.min_chapters,
        max_chapters: settings.max_chapters,
        default_chapters: settings.default_chapters,
        max_categories: settings.max_categories,
        max_tags: settings.max_tags,
        max_active_jobs_per_user: settings.max_active_jobs_per_user,
        daily_job_limit: settings.daily_job_limit,
        max_top_up_attempts: settings.max_top_up_attempts,
        job_timeout_minutes: settings.job_timeout_minutes,
        test_max_chars_per_chapter: settings.test_max_chars_per_chapter,
        auto_submit: settings.auto_submit,
      },
    });
    if (!data) {
      toast.error(mutationFailure(response, error).message);
    } else {
      setSettings(data);
      toast.success(t("aiStory.saved"));
    }
    setSaving(null);
  }

  async function refund(jobId: string) {
    const { data, error, response } = await browserApi.POST(
      "/api/v1/admin/ai-stories/jobs/{job_id}/refund",
      {
        params: { path: { job_id: jobId } },
        body: { reason: "admin manual refund" },
      },
    );
    if (!data) {
      toast.error(mutationFailure(response, error).message);
      return;
    }
    toast.success(t("aiStory.refundedMessage"));
    setJobs((current) =>
      current.map((job) =>
        job.id === data.id ? { ...job, refund_coins: data.refund_coins } : job,
      ),
    );
  }

  const numeric: { key: keyof Settings; label: Parameters<typeof t>[0] }[] = [
    { key: "min_chapters", label: "aiStory.minChapters" },
    { key: "max_chapters", label: "aiStory.maxChapters" },
    { key: "default_chapters", label: "aiStory.defaultChapters" },
    { key: "max_categories", label: "aiStory.maxCategories" },
    { key: "max_tags", label: "aiStory.maxTags" },
    { key: "max_active_jobs_per_user", label: "aiStory.maxActiveJobs" },
    { key: "daily_job_limit", label: "aiStory.dailyLimit" },
    { key: "max_top_up_attempts", label: "aiStory.topUps" },
    { key: "job_timeout_minutes", label: "aiStory.timeout" },
    { key: "test_max_chars_per_chapter", label: "aiStory.testChars" },
  ];

  return (
    <div className="flex flex-col gap-(--density-section)">
      <section className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)">
        <h2 className="font-heading text-lg font-medium">{t("aiStory.pricesTitle")}</h2>
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b border-border text-left text-xs text-muted-foreground">
                <th className="py-2">{t("aiStory.wordCount")}</th>
                <th className="py-2">{t("aiStory.coinsPerChapter")}</th>
                <th className="py-2">{t("aiStory.activeLabel")}</th>
              </tr>
            </thead>
            <tbody>
              {prices.map((price, index) => (
                <tr key={price.word_count} className="border-b border-border/60">
                  <td className="py-2">{price.word_count.toLocaleString()}</td>
                  <td className="py-2">
                    <Input
                      className="w-28"
                      type="number"
                      min={0}
                      value={price.coins_per_chapter}
                      onChange={(event) =>
                        setPrices((current) =>
                          current.map((item, itemIndex) =>
                            itemIndex === index
                              ? { ...item, coins_per_chapter: Number(event.target.value) }
                              : item,
                          ),
                        )
                      }
                    />
                  </td>
                  <td className="py-2">
                    <Checkbox
                      checked={price.is_active}
                      onCheckedChange={(value) =>
                        setPrices((current) =>
                          current.map((item, itemIndex) =>
                            itemIndex === index ? { ...item, is_active: value === true } : item,
                          ),
                        )
                      }
                    />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <Button className="w-fit" disabled={saving !== null} onClick={() => void savePrices()}>
          {saving === "prices" ? t("aiStory.saving") : t("aiStory.save")}
        </Button>
      </section>

      <section className="flex flex-col gap-3 rounded-xl border border-border p-(--density-inset)">
        <h2 className="font-heading text-lg font-medium">{t("aiStory.settingsTitle")}</h2>
        <div className="flex flex-wrap gap-4">
          {(
            [
              ["enabled", "aiStory.enabledLabel"],
              ["test_mode", "aiStory.testModeLabel"],
              ["auto_submit", "aiStory.autoSubmitLabel"],
            ] as const
          ).map(([key, label]) => (
            <span key={key} className="flex items-center gap-2 text-sm">
              <Checkbox
                checked={settings[key]}
                onCheckedChange={(value) =>
                  setSettings((current) => ({ ...current, [key]: value === true }))
                }
              />
              <span>{t(label)}</span>
            </span>
          ))}
        </div>
        <div className="grid gap-(--density-gap) sm:grid-cols-2 lg:grid-cols-3">
          {numeric.map((field) => (
            <div key={field.key} className="flex flex-col gap-1.5">
              <Label htmlFor={`ai-setting-${field.key}`}>{t(field.label)}</Label>
              <Input
                id={`ai-setting-${field.key}`}
                type="number"
                value={Number(settings[field.key])}
                onChange={(event) =>
                  setSettings((current) => ({
                    ...current,
                    [field.key]: Number(event.target.value),
                  }))
                }
              />
            </div>
          ))}
        </div>
        <Button className="w-fit" disabled={saving !== null} onClick={() => void saveSettings()}>
          {saving === "settings" ? t("aiStory.saving") : t("aiStory.save")}
        </Button>
      </section>

      <section className="flex flex-col gap-3">
        <h2 className="font-heading text-lg font-medium">{t("aiStory.jobsTitle")}</h2>
        {jobs.length === 0 ? (
          <p className="text-sm text-muted-foreground">{t("aiStory.jobsEmpty")}</p>
        ) : (
          <div className="overflow-x-auto rounded-xl border border-border">
            <table className="w-full text-sm">
              <thead>
                <tr className="border-b border-border text-left text-xs text-muted-foreground">
                  <th className="p-2">{t("aiStory.user")}</th>
                  <th className="p-2">{t("aiStory.status")}</th>
                  <th className="p-2">{t("aiStory.chaptersLabel")}</th>
                  <th className="p-2">{t("aiStory.cost")}</th>
                  <th className="p-2">{t("aiStory.refunded")}</th>
                  <th className="p-2" />
                </tr>
              </thead>
              <tbody>
                {jobs.map((job) => (
                  <tr key={job.id} className="border-b border-border/60">
                    <td className="p-2 font-mono text-xs">{job.user_id}</td>
                    <td className="p-2">
                      <Badge variant="outline">{job.status}</Badge>
                    </td>
                    <td className="p-2">
                      {job.generated_chapters}/{job.chapter_count}
                    </td>
                    <td className="p-2">{formatCoins(job.coin_cost)}</td>
                    <td className="p-2">{formatCoins(job.refund_coins)}</td>
                    <td className="p-2">
                      {job.coin_cost > job.refund_coins ? (
                        <Button size="sm" variant="outline" onClick={() => void refund(job.id)}>
                          {t("aiStory.refund")}
                        </Button>
                      ) : null}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
}
