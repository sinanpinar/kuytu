"use client";

import { useEffect, useMemo, useState } from "react";
import Link from "next/link";
import { WandSparklesIcon, XIcon } from "lucide-react";
import { toast } from "sonner";

import { CategoryPicker } from "@/components/stories/category-picker";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import { SelectField } from "@/components/ui/select-field";
import { Textarea } from "@/components/ui/textarea";
import { browserApi } from "@/lib/api/client";
import { mutationFailure } from "@/lib/api/failure";
import type { components } from "@/lib/api/types";
import { formatCoins, formatNumber } from "@/lib/format";
import { t } from "@/lib/i18n";
import { newIdempotencyKey } from "@/lib/money";
import { cn } from "@/lib/utils";

type Config = components["schemas"]["AiConfigDto"];
type Job = components["schemas"]["AiJobDto"];
type Option = { id: number; name: string };
type JobStatus = NonNullable<Job["status"]>;

const WORD_OPTIONS = [500, 1000, 1500, 2000] as const;
const ACTIVE = new Set<JobStatus>(["queued", "running", "awaiting_top_up"]);

/** A tone per lifecycle state, so the job list reads at a glance. */
function jobVariant(status: JobStatus): "default" | "secondary" | "outline" | "destructive" {
  if (status === "completed") return "default";
  if (status === "failed" || status === "expired") return "destructive";
  if (status === "cancelled") return "outline";
  return "secondary";
}

function jobProgress(job: Job): number {
  if (job.status === "completed") return 100;
  if (job.chapter_count <= 0) return 0;
  return Math.min(100, Math.round((job.generated_chapters / job.chapter_count) * 100));
}

export function AiStoryForm({
  config,
  categories,
  tags,
  initialJobs,
}: {
  config: Config;
  categories: Option[];
  tags: Option[];
  initialJobs: Job[];
}) {
  const [jobs, setJobs] = useState<Job[]>(initialJobs);
  const [topic, setTopic] = useState("");
  const [style, setStyle] = useState("");
  const [chapters, setChapters] = useState(config.settings.default_chapters);
  const [words, setWords] = useState<number>(WORD_OPTIONS[1]);
  const [categoryIds, setCategoryIds] = useState<number[]>([]);
  const [tagIds, setTagIds] = useState<number[]>([]);
  const [firstFree, setFirstFree] = useState(true);
  const [chapterPrice, setChapterPrice] = useState(15);
  const [pending, setPending] = useState(false);

  const tier = useMemo(
    () => config.prices.find((price) => price.word_count === words),
    [config.prices, words],
  );
  const coinsPerChapter = tier?.coins_per_chapter ?? 0;
  // The number input only carries `min`/`max` attributes, which a typed value ignores: clamping
  // here keeps the live price from quoting a chapter count the API would reject.
  const clampChapters = (raw: string) => {
    const parsed = Number.parseInt(raw, 10);
    if (!Number.isFinite(parsed)) return config.settings.min_chapters;
    return Math.min(config.settings.max_chapters, Math.max(config.settings.min_chapters, parsed));
  };
  // An emptied number input yields NaN; the summary must not print "NaN coins".
  const effectiveChapters = Number.isFinite(chapters) ? Math.max(0, chapters) : 0;
  const total = coinsPerChapter * effectiveChapters;
  const blocked = !config.enabled || (config.test_mode && !config.is_admin);
  const unaffordable = total > config.balance;

  const active = jobs.some((job) => ACTIVE.has(job.status));
  useEffect(() => {
    if (!active) return;
    const timer = window.setInterval(async () => {
      const { data } = await browserApi.GET("/api/v1/ai-stories/jobs");
      if (data) setJobs(data);
    }, 4000);
    return () => window.clearInterval(timer);
  }, [active]);

  async function submit(event: React.FormEvent) {
    event.preventDefault();
    if (blocked || unaffordable || topic.trim().length < 10) return;
    setPending(true);
    try {
      const { data, error, response } = await browserApi.POST("/api/v1/ai-stories/jobs", {
        body: {
          // `crypto.randomUUID` only exists in secure contexts, so this must not be inlined:
          // on a plain-http origin it throws and the form would never leave its pending state.
          idempotency_key: newIdempotencyKey(),
          topic: topic.trim(),
          style: style.trim() || null,
          chapter_count: chapters,
          words_per_chapter: words as 500 | 1000 | 1500 | 2000,
          category_ids: categoryIds,
          tag_ids: tagIds,
          first_chapter_free: firstFree,
          chapter_price_coins: chapterPrice,
        },
      });

      if (!data) {
        toast.error(mutationFailure(response, error).message);
      } else {
        toast.success(t("aiStory.created"));
        setJobs((current) => [data, ...current]);
        setTopic("");
      }
    } catch {
      // A thrown request must not leave the button on “Starting…” forever.
      toast.error(t("aiStory.failed"));
    } finally {
      setPending(false);
    }
  }

  async function cancel(jobId: string) {
    const { data, error, response } = await browserApi.POST(
      "/api/v1/ai-stories/jobs/{job_id}/cancel",
      { params: { path: { job_id: jobId } } },
    );
    if (!data) {
      toast.error(mutationFailure(response, error).message);
      return;
    }
    toast.success(t("aiStory.cancelled"));
    setJobs((current) => current.map((job) => (job.id === data.id ? data : job)));
  }
  return (
    <div className="flex flex-col gap-(--density-section)">
      {!config.enabled ? (
        <Alert variant="destructive">
          <AlertTitle>{t("aiStory.disabledTitle")}</AlertTitle>
          <AlertDescription>{t("aiStory.disabledDescription")}</AlertDescription>
        </Alert>
      ) : null}
      {config.test_mode ? (
        <Alert>
          <AlertTitle>{t("aiStory.testModeTitle")}</AlertTitle>
          <AlertDescription>{t("aiStory.testModeDescription")}</AlertDescription>
        </Alert>
      ) : null}

      <form
        onSubmit={submit}
        className="grid gap-(--density-section) lg:grid-cols-[minmax(0,1fr)_20rem] lg:items-start"
      >
        <div className="flex min-w-0 flex-col gap-(--density-section)">
          <Card>
            <CardHeader className="border-b">
              <CardTitle>{t("aiStory.briefTitle")}</CardTitle>
              <CardDescription>{t("aiStory.briefDescription")}</CardDescription>
            </CardHeader>
            <CardContent className="flex flex-col gap-(--density-stack) pt-(--card-spacing)">
              <div className="flex flex-col gap-1.5">
                <Label htmlFor="ai-topic">{t("aiStory.topicLabel")}</Label>
                <Textarea
                  id="ai-topic"
                  rows={6}
                  value={topic}
                  onChange={(event) => setTopic(event.target.value)}
                  disabled={blocked}
                />
                <p className="text-xs text-muted-foreground">{t("aiStory.topicHint")}</p>
              </div>

              <div className="flex flex-col gap-1.5">
                <Label htmlFor="ai-style">{t("aiStory.styleLabel")}</Label>
                <Input
                  id="ai-style"
                  value={style}
                  onChange={(event) => setStyle(event.target.value)}
                  disabled={blocked}
                />
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader className="border-b">
              <CardTitle>{t("aiStory.structureTitle")}</CardTitle>
              <CardDescription>{t("aiStory.structureDescription")}</CardDescription>
            </CardHeader>
            <CardContent className="grid gap-(--density-stack) pt-(--card-spacing)">
              <div className="grid gap-(--density-gap) sm:grid-cols-2">
                <div className="flex flex-col gap-1.5">
                  <Label htmlFor="ai-chapters">{t("aiStory.chaptersLabel")}</Label>
                  <Input
                    id="ai-chapters"
                    type="number"
                    min={config.settings.min_chapters}
                    max={config.settings.max_chapters}
                    value={chapters}
                    onChange={(event) => setChapters(clampChapters(event.target.value))}
                    disabled={blocked}
                  />
                  <p className="text-xs text-muted-foreground">
                    {t("aiStory.chaptersRange")}: {config.settings.min_chapters}–
                    {config.settings.max_chapters}
                  </p>
                </div>
                <div className="flex flex-col gap-1.5">
                  <Label htmlFor="ai-words">{t("aiStory.wordsLabel")}</Label>
                  <SelectField
                    id="ai-words"
                    name="words"
                    value={String(words)}
                    onChange={(value) => setWords(Number(value))}
                    options={config.prices.map((price) => ({
                      value: String(price.word_count),
                      label: `${price.word_count.toLocaleString()} ${t("aiStory.wordsOption")}`,
                    }))}
                  />
                  <p className="text-xs text-muted-foreground">
                    {formatCoins(coinsPerChapter)} {t("aiStory.perChapter")}
                  </p>
                </div>
              </div>

              <div className="grid gap-(--density-gap) sm:grid-cols-2">
                <div className="flex flex-col gap-1.5">
                  <Label htmlFor="ai-chapter-price">{t("aiStory.chapterPriceLabel")}</Label>
                  <Input
                    id="ai-chapter-price"
                    type="number"
                    min={0}
                    className="w-32"
                    value={chapterPrice}
                    onChange={(event) => setChapterPrice(Number(event.target.value))}
                  />
                </div>
                <div className="flex flex-col gap-1.5">
                  <span className="flex h-(--density-control) items-center gap-2 text-sm">
                    <Checkbox
                      id="ai-first-free"
                      checked={firstFree}
                      onCheckedChange={(value) => setFirstFree(value === true)}
                    />
                    <Label htmlFor="ai-first-free" className="font-normal">
                      {t("aiStory.firstFreeLabel")}
                    </Label>
                  </span>
                  <p className="text-xs text-muted-foreground">{t("aiStory.firstFreeHint")}</p>
                </div>
              </div>
            </CardContent>
          </Card>
          <Card>
            <CardHeader className="border-b">
              <CardTitle>{t("aiStory.catalogTitle")}</CardTitle>
              <CardDescription>{t("aiStory.catalogDescription")}</CardDescription>
            </CardHeader>
            <CardContent className="flex flex-col gap-(--density-stack) pt-(--card-spacing)">
              <div className="flex min-w-0 flex-col gap-2">
                <span className="text-sm leading-none font-medium">
                  {t("aiStory.categoriesLabel")}
                </span>
                <CategoryPicker
                  categories={categories}
                  selected={categoryIds}
                  idPrefix="ai-category"
                  disabled={blocked}
                  onChange={setCategoryIds}
                  hint={t("aiStory.categoriesHint")}
                  className="auto-rows-[2rem] max-h-[12.25rem] gap-1.5 p-1.5"
                />
              </div>

              <TagPicker
                tags={tags}
                selected={tagIds}
                max={config.settings.max_tags}
                disabled={blocked}
                onChange={setTagIds}
              />
            </CardContent>
          </Card>
        </div>

        <aside className="flex flex-col gap-(--density-gap) lg:sticky lg:top-24">
          <section
            aria-labelledby="ai-story-summary"
            className="flex flex-col gap-(--density-stack) rounded-xl border border-border bg-card p-(--density-inset)"
          >
            <h2 id="ai-story-summary" className="font-heading text-sm font-medium">
              {t("aiStory.summaryTitle")}
            </h2>

            <dl className="flex flex-col gap-2 text-sm">
              <SummaryRow
                label={t("aiStory.chaptersLabel")}
                value={formatNumber(effectiveChapters)}
              />
              <SummaryRow
                label={t("aiStory.wordsLabel")}
                value={`${formatNumber(words)} ${t("aiStory.wordsOption")}`}
              />
              <SummaryRow
                label={t("aiStory.priceLabel")}
                value={`${formatCoins(coinsPerChapter)} ${t("aiStory.perChapter")}`}
              />
            </dl>

            <div className="flex flex-col gap-1 border-t border-border pt-(--density-gap)">
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-sm text-muted-foreground">{t("aiStory.totalLabel")}</span>
                <span className="font-heading text-xl font-medium tracking-tight tabular-nums">
                  {formatCoins(total)}
                </span>
              </div>
              <p className="text-xs text-muted-foreground">
                {t("aiStory.balanceLabel")}:{" "}
                <strong className="font-medium text-foreground">
                  {formatCoins(config.balance)}
                </strong>
              </p>
              {unaffordable ? (
                <p className="text-xs text-destructive">{t("aiStory.insufficient")}</p>
              ) : null}
            </div>

            <Button
              type="submit"
              size="lg"
              className="w-full"
              disabled={blocked || unaffordable || pending || topic.trim().length < 10}
            >
              {pending ? t("aiStory.submitting") : t("aiStory.submit")}
              <WandSparklesIcon aria-hidden="true" data-icon="inline-end" />
            </Button>
            <p className="text-xs leading-relaxed text-muted-foreground">
              {t("aiStory.submitNote")}
            </p>
          </section>
        </aside>
      </form>
      <Card>
        <CardHeader className="border-b">
          <CardTitle className="flex flex-wrap items-center gap-2">
            {t("aiStory.activeJobs")}
            {jobs.length > 0 ? <Badge variant="secondary">{jobs.length}</Badge> : null}
          </CardTitle>
          <CardDescription>{t("aiStory.jobsDescription")}</CardDescription>
        </CardHeader>
        <CardContent className="pt-(--card-spacing)">
          {jobs.length === 0 ? (
            <p className="text-sm text-muted-foreground">{t("aiStory.jobsEmpty")}</p>
          ) : (
            <ul className="flex flex-col gap-2">
              {jobs.map((job) => (
                <li
                  key={job.id}
                  className="flex flex-col gap-2 rounded-lg border border-border p-(--density-inset)"
                >
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div className="flex min-w-0 flex-col gap-1">
                      <span className="flex flex-wrap items-center gap-2 text-sm">
                        <Badge variant={jobVariant(job.status)}>{job.status}</Badge>
                        {job.is_test ? (
                          <Badge variant="outline">{t("aiStory.testBadge")}</Badge>
                        ) : null}
                        <span className="text-muted-foreground tabular-nums">
                          {job.generated_chapters}/{job.chapter_count}
                        </span>
                      </span>
                      <span className="text-xs text-muted-foreground">
                        {t("aiStory.cost")}: {formatCoins(job.coin_cost)}
                        {job.refund_coins > 0
                          ? ` · ${t("aiStory.refunded")}: ${formatCoins(job.refund_coins)}`
                          : ""}
                      </span>
                    </div>
                    <span className="flex flex-wrap items-center gap-2">
                      {job.story_id ? (
                        <Link
                          href={`/studio/story/${job.story_id}`}
                          className="text-sm underline underline-offset-4"
                        >
                          {t("aiStory.storyReady")}
                        </Link>
                      ) : null}
                      {job.status === "queued" ? (
                        <Button size="sm" variant="outline" onClick={() => void cancel(job.id)}>
                          {t("aiStory.cancel")}
                        </Button>
                      ) : null}
                    </span>
                  </div>
                  {ACTIVE.has(job.status) ? (
                    <Progress
                      value={jobProgress(job)}
                      aria-label={t("aiStory.progress")}
                      className="gap-2"
                    >
                      <span className="text-xs text-muted-foreground">{t("aiStory.progress")}</span>
                    </Progress>
                  ) : null}
                  {job.error_detail ? (
                    <p className="text-xs text-destructive">{job.error_detail}</p>
                  ) : null}
                </li>
              ))}
            </ul>
          )}
        </CardContent>
      </Card>
    </div>
  );
}

/** One label/value line of the order summary. */
function SummaryRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-2">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="font-medium tabular-nums">{value}</dd>
    </div>
  );
}
/**
 * Tag checkboxes in a bounded scroll box. The catalogue can hold dozens of tags, so the list
 * never grows the page: it scrolls, and the current selection is mirrored as removable chips.
 */
function TagPicker({
  tags,
  selected,
  max,
  disabled,
  onChange,
}: {
  tags: Option[];
  selected: number[];
  max: number;
  disabled: boolean;
  onChange: (next: number[]) => void;
}) {
  const atLimit = selected.length >= max;
  const selectedTags = tags.filter((tag) => selected.includes(tag.id));

  function toggleTag(id: number) {
    if (selected.includes(id)) {
      onChange(selected.filter((value) => value !== id));
    } else if (!atLimit) {
      onChange([...selected, id]);
    }
  }

  return (
    <fieldset className="flex min-w-0 flex-col gap-2">
      <legend className="w-full">
        <span className="flex items-center justify-between gap-2 text-sm leading-none font-medium">
          <span>{t("aiStory.tagsLabel")}</span>
          <span className="text-xs font-normal text-muted-foreground tabular-nums">
            {selected.length}/{max}
          </span>
        </span>
      </legend>

      {selectedTags.length > 0 ? (
        <div className="flex flex-wrap items-center gap-1.5">
          {selectedTags.map((tag) => (
            <button
              key={tag.id}
              type="button"
              disabled={disabled}
              onClick={() => toggleTag(tag.id)}
              className="inline-flex h-7 max-w-full items-center gap-1 rounded-full border border-border bg-muted/60 pr-1.5 pl-2.5 text-xs font-medium transition-colors hover:bg-muted disabled:pointer-events-none disabled:opacity-50"
            >
              <span className="truncate">{tag.name}</span>
              <XIcon aria-hidden="true" className="size-3 shrink-0" />
              <span className="sr-only">{t("aiStory.removeTag")}</span>
            </button>
          ))}
        </div>
      ) : (
        <p className="text-xs text-muted-foreground">{t("aiStory.noTagsSelected")}</p>
      )}

      {tags.length === 0 ? (
        <p className="text-xs text-muted-foreground">{t("aiStory.tagsEmpty")}</p>
      ) : (
        <div className="grid max-h-56 grid-cols-1 gap-x-2 gap-y-1 overflow-y-auto rounded-lg border border-input bg-background p-1.5 sm:grid-cols-2 xl:grid-cols-3">
          {tags.map((tag) => {
            const isChecked = selected.includes(tag.id);
            const isBlocked = disabled || (atLimit && !isChecked);
            const labelId = `ai-tag-${tag.id}-label`;
            return (
              // The whole row toggles the tag: Base UI keeps the `id` on the hidden form input, so
              // a `htmlFor` label would not activate the visible checkbox. Clicks that land on the
              // checkbox itself are left to it, otherwise the toggle would run twice.
              <div
                key={tag.id}
                onClick={(event) => {
                  if ((event.target as HTMLElement).closest('[role="checkbox"]')) return;
                  if (!isBlocked) toggleTag(tag.id);
                }}
                className={cn(
                  "flex h-8 min-w-0 items-center gap-2 rounded-md px-2 text-sm transition-colors",
                  isBlocked ? "cursor-not-allowed opacity-60" : "cursor-pointer hover:bg-muted/60",
                  isChecked && "bg-primary/5 font-medium",
                )}
              >
                <Checkbox
                  id={`ai-tag-${tag.id}`}
                  aria-labelledby={labelId}
                  checked={isChecked}
                  disabled={isBlocked}
                  onCheckedChange={() => toggleTag(tag.id)}
                />
                <span id={labelId} className="truncate" title={tag.name}>
                  {tag.name}
                </span>
              </div>
            );
          })}
        </div>
      )}

      <p className="text-xs text-muted-foreground">{t("aiStory.tagsHint")}</p>
    </fieldset>
  );
}
