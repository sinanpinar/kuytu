import { t } from "@/lib/i18n";

/**
 * Every colour token, rendered as a swatch. Class names stay literal so Tailwind can see
 * them at build time; the theme class on <html> swaps the values behind each one.
 */
const COLOR_TOKENS = [
  { name: "background", className: "bg-background" },
  { name: "card", className: "bg-card" },
  { name: "popover", className: "bg-popover" },
  { name: "foreground", className: "bg-foreground" },
  { name: "primary", className: "bg-primary" },
  { name: "secondary", className: "bg-secondary" },
  { name: "muted", className: "bg-muted" },
  { name: "accent", className: "bg-accent" },
  { name: "destructive", className: "bg-destructive" },
  { name: "coin", className: "bg-coin" },
  { name: "success", className: "bg-success" },
  { name: "warning", className: "bg-warning" },
  { name: "border", className: "bg-border" },
  { name: "ring", className: "bg-ring" },
  { name: "chart-1", className: "bg-chart-1" },
  { name: "chart-2", className: "bg-chart-2" },
  { name: "chart-3", className: "bg-chart-3" },
  { name: "chart-4", className: "bg-chart-4" },
  { name: "chart-5", className: "bg-chart-5" },
] as const;

export function ColorTokens() {
  return (
    <section className="flex flex-col gap-(--density-gap)">
      <h2 className="font-heading text-lg font-medium tracking-tight">
        {t("devUi.sections.tokens")}
      </h2>
      <ul className="grid grid-cols-2 gap-(--density-gap) sm:grid-cols-3 lg:grid-cols-4">
        {COLOR_TOKENS.map((token) => (
          <li
            key={token.name}
            className="flex items-center gap-(--density-gap) rounded-lg border border-border bg-card p-2"
          >
            <span
              aria-hidden="true"
              className={`size-8 shrink-0 rounded-md border border-border ${token.className}`}
            />
            <code className="truncate text-xs text-muted-foreground">--{token.name}</code>
          </li>
        ))}
      </ul>
    </section>
  );
}
