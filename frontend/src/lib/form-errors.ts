import type { FieldValues, Path, UseFormSetError } from "react-hook-form";

/**
 * Binds a server-side validation error to the input it belongs to.
 *
 * The backend names the offending request field in `error.field` (`"display_name"`), which is
 * snake_case. A form is rendered with its own paths, so the caller passes the paths it actually
 * renders plus an alias map for the names that differ (`content_warning` → `contentWarning`).
 *
 * Returns `true` when the message was bound inline; `false` means the field is not part of this
 * form (or the backend named none) and the caller should show a form-level alert instead.
 */
export function bindServerFieldError<T extends FieldValues>(
  setError: UseFormSetError<T>,
  field: string | undefined,
  message: string,
  rendered: readonly Path<T>[],
  aliases: Readonly<Record<string, Path<T>>> = {},
): boolean {
  if (!field) return false;

  const aliased = aliases[field];
  const path = aliased ?? rendered.find((candidate) => candidate === field);
  if (!path) return false;

  setError(path, { type: "server", message });
  return true;
}
