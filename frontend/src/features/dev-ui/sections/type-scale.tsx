import { t } from "@/lib/i18n";

const SCALE = [
  { className: "text-xs", label: "text-xs · 12" },
  { className: "text-sm", label: "text-sm · 14" },
  { className: "text-base", label: "text-base · 16" },
  { className: "text-lg", label: "text-lg · 18" },
  { className: "text-xl", label: "text-xl · 20" },
  { className: "text-2xl", label: "text-2xl · 24" },
  { className: "text-3xl", label: "text-3xl · 30" },
  { className: "text-4xl", label: "text-4xl · 36" },
] as const;

/** Shows the three families and the type scale, including a reading sample in Literata. */
export function TypeScale() {
  return (
    <section className="flex flex-col gap-(--density-stack)">
      <h2 className="font-heading text-lg font-medium tracking-tight">
        {t("devUi.sections.typography")}
      </h2>

      <div className="grid gap-(--density-gap) sm:grid-cols-3">
        <div className="rounded-lg border border-border bg-card p-3">
          <p className="text-xs text-muted-foreground">--font-sans</p>
          <p className="font-sans text-lg">Figtree 0123456789</p>
        </div>
        <div className="rounded-lg border border-border bg-card p-3">
          <p className="text-xs text-muted-foreground">--font-serif</p>
          <p className="font-serif text-lg">Literata 0123456789</p>
        </div>
        <div className="rounded-lg border border-border bg-card p-3">
          <p className="text-xs text-muted-foreground">--font-mono</p>
          <p className="font-mono text-lg">Geist Mono 0123456789</p>
        </div>
      </div>

      <ul className="flex flex-col gap-1">
        {SCALE.map((entry) => (
          <li key={entry.className} className="flex items-baseline gap-3">
            <span className="w-28 shrink-0 font-mono text-xs text-muted-foreground">
              {entry.label}
            </span>
            <span className={entry.className}>Aa — The quiet reader</span>
          </li>
        ))}
      </ul>

      <article
        className="rounded-lg border border-border bg-card p-4 font-serif"
        style={{
          fontSize: "var(--reader-font-size)",
          lineHeight: "var(--reader-line-height)",
          maxWidth: "var(--reader-measure)",
        }}
      >
        <h3 className="mb-2 font-heading text-base font-medium">
          {t("devUi.sections.typographySample")}
        </h3>
        <p>{t("devUi.sample.paragraph")}</p>
      </article>
    </section>
  );
}
