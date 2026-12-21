import { messages } from "@/messages/en";

/** Every dotted path to a leaf string in the catalogue, at any depth. */
type Leaves<Value> = {
  [Key in keyof Value & string]: Value[Key] extends string ? Key : `${Key}.${Leaves<Value[Key]>}`;
}[keyof Value & string];

export type MessagePath = Leaves<typeof messages>;

/**
 * Resolves copy by its dotted path. Kept deliberately small: the catalog is a plain object,
 * so a missing key is a type error at the call site rather than a runtime fallback.
 */
export function t(path: MessagePath, vars?: Record<string, string | number>): string {
  const value = path
    .split(".")
    .reduce<unknown>(
      (current, part) =>
        current && typeof current === "object"
          ? (current as Record<string, unknown>)[part]
          : undefined,
      messages,
    );

  if (typeof value !== "string") {
    throw new Error(`Missing message for "${path}"`);
  }

  // Optional named placeholders (`{field}`); without `vars` the string is returned untouched, so
  // every existing call site keeps its behaviour.
  if (!vars) return value;
  return value.replace(/\{(\w+)\}/g, (match, key: string) =>
    key in vars ? String(vars[key]) : match,
  );
}
