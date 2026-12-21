/** Inline field error, announced to screen readers (memory-bank/reference/frontend.md). */
export function FieldMessage({ message }: { message?: string }) {
  if (!message) return null;
  return (
    <p role="alert" className="text-xs text-destructive">
      {message}
    </p>
  );
}
