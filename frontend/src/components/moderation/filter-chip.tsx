import Link from "next/link";

type Props = {
  href: string;
  /** The chip's value is the one currently applied. */
  active: boolean;
  /** A chip that changes a case's urgency reads as a warning, not as navigation. */
  destructive?: boolean;
  children: React.ReactNode;
};

/**
 * One filter chip: a link that toggles a single query value and preserves the rest.
 *
 * The staff lists are driven by the URL, so a filter is a link and never local state — a filtered
 * view is shareable and the back button works. `aria-current` is what the browser spec asserts on,
 * so a chip's active state is not only a colour.
 */
export function FilterChip({ href, active, destructive = false, children }: Props) {
  const tone = active
    ? destructive
      ? "border-destructive bg-destructive text-white"
      : "border-primary bg-primary text-primary-foreground"
    : "border-border text-muted-foreground hover:bg-muted hover:text-foreground";

  return (
    <Link
      href={href}
      aria-current={active ? "page" : undefined}
      className={`rounded-full border px-2.5 py-0.5 transition-colors ${tone}`}
    >
      {children}
    </Link>
  );
}
