import { cn } from "@/lib/utils";

type Props = {
  /** Display name (or username) the initials are derived from. */
  name: string;
  size?: "sm" | "md" | "lg";
  className?: string;
};

/** The first letters of up to two words; a single-word name keeps its first two characters. */
export function initialsOf(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  const first = parts[0];
  if (!first) return "?";
  if (parts.length === 1) return first.slice(0, 2).toUpperCase();
  const second = parts[1] ?? "";
  return `${first.slice(0, 1)}${second.slice(0, 1)}`.toUpperCase();
}

/**
 * The author's mark: initials in a tinted circle.
 *
 * There is no avatar upload (the profile has no image column), so the mark is derived from the
 * name — the same choice the site logo makes. Purely decorative (`aria-hidden`), because the name
 * is always rendered next to it.
 */
export function AuthorAvatar({ name, size = "sm", className }: Props) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "grid shrink-0 place-items-center rounded-full bg-primary/15 font-heading font-semibold text-primary ring-1 ring-primary/25",
        size === "lg" && "size-20 text-2xl",
        size === "md" && "size-11 text-base",
        size === "sm" && "size-8 text-xs",
        className,
      )}
    >
      {initialsOf(name)}
    </span>
  );
}
