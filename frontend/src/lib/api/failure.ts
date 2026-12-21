import { normalizeError } from "@/lib/errors";

export type MutationFailure = { message: string; field?: string; retryAfter?: number };

/**
 * Turns a tunnel/upstream failure into English copy, keeping the `Retry-After` hint and the
 * request field the backend named (a form can bind that message inline).
 */
export function mutationFailure(response: Response, body: unknown): MutationFailure {
  const { message, field, retryAfter } = normalizeError({
    status: response.status,
    body,
    headers: response.headers,
  });

  return {
    message,
    ...(field ? { field } : {}),
    ...(retryAfter !== undefined ? { retryAfter } : {}),
  };
}
