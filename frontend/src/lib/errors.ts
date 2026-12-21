import { messages, type ErrorCode } from "@/messages/en";

/**
 * One normalised error shape for the whole app. `message` is always our English copy chosen by
 * `code`; the backend's own `message` is kept in `details` for development only and must never
 * be rendered — the copy a reader sees is decided here, not upstream.
 */
export type ApiError = {
  code: ErrorCode;
  message: string;
  status: number;
  /** Request field a validation error belongs to (`body.email` → `email`). */
  field?: string;
  requestId?: string;
  /** Seconds, from `Retry-After` on a 429. */
  retryAfter?: number;
  /** Raw backend text. Development display only. */
  details?: string;
};

const FALLBACK: ErrorCode = "CLIENT_UNEXPECTED";

const STATUS_CODES: Record<number, ErrorCode> = {
  401: "UNAUTHORIZED",
  402: "PAYMENT_FAILED",
  403: "FORBIDDEN",
  404: "NOT_FOUND",
  409: "CONFLICT",
  422: "VALIDATION_ERROR",
  429: "RATE_LIMITED",
  502: FALLBACK,
  503: FALLBACK,
};

export function isErrorCode(value: unknown): value is ErrorCode {
  return typeof value === "string" && Object.hasOwn(messages.errors, value);
}

/** English copy for a backend/client code, with a safe fallback for unknown codes. */
export function messageForCode(code: string): string {
  return isErrorCode(code) ? messages.errors[code] : messages.errors[FALLBACK];
}

type HeaderSource = { get(name: string): string | null } | null | undefined;

type NormalizeInput = {
  status: number;
  body?: unknown;
  headers?: HeaderSource;
};

function readCode(body: unknown): string | null {
  if (!body || typeof body !== "object") return null;
  const error = (body as { error?: unknown }).error;
  if (!error || typeof error !== "object") return null;
  const code = (error as { code?: unknown }).code;
  return typeof code === "string" ? code : null;
}

function readBackendMessage(body: unknown): string | undefined {
  if (!body || typeof body !== "object") return undefined;
  const error = (body as { error?: unknown }).error;
  if (!error || typeof error !== "object") return undefined;
  const message = (error as { message?: unknown }).message;
  return typeof message === "string" ? message : undefined;
}

function readField(body: unknown): string | undefined {
  if (!body || typeof body !== "object") return undefined;
  const error = (body as { error?: unknown }).error;
  if (!error || typeof error !== "object") return undefined;
  const field = (error as { field?: unknown }).field;
  return typeof field === "string" && field.length > 0 ? field : undefined;
}

function parseRetryAfter(headers: HeaderSource): number | undefined {
  const raw = headers?.get("retry-after");
  if (!raw) return undefined;
  const seconds = Number.parseInt(raw, 10);
  return Number.isFinite(seconds) && seconds >= 0 ? seconds : undefined;
}

/**
 * Maps an upstream (or synthetic) failure to `ApiError`. A known backend code always wins over
 * the status-based guess, so `CHAPTER_LOCKED` keeps its meaning even though it is a 402 — and
 * two different 409s never collapse into one sentence.
 */
export function normalizeError({ status, body, headers }: NormalizeInput): ApiError {
  const backendCode = readCode(body);
  const code =
    backendCode && isErrorCode(backendCode) ? backendCode : (STATUS_CODES[status] ?? FALLBACK);
  const field = readField(body);

  return {
    code,
    message: messageForCode(code),
    status,
    ...(field ? { field } : {}),
    requestId: headers?.get("x-request-id") ?? undefined,
    retryAfter: parseRetryAfter(headers),
    details: readBackendMessage(body),
  };
}

/** Builds an error for a failure that never reached the backend (network, timeout). */
export function networkError(): ApiError {
  return { code: "CLIENT_NETWORK", message: messageForCode("CLIENT_NETWORK"), status: 503 };
}

/** Builds an error the BFF raises itself (for example a rejected CSRF check). */
export function clientError(code: ErrorCode, status: number): ApiError {
  return { code, message: messageForCode(code), status };
}

type LocalizeInput = {
  status: number;
  body: unknown;
  headers?: HeaderSource;
  /** `details` (the raw backend text) is attached only when this is true. */
  includeDetails: boolean;
};

/**
 * Rewrites a backend error payload so the browser only ever sees our English copy: the `code`
 * and any extra fields survive, `message` is replaced. Returns `null` when the body is not an
 * error shape, in which case the caller relays it untouched (including 204/304).
 */
export function localizeErrorPayload({
  status,
  body,
  headers,
  includeDetails,
}: LocalizeInput): string | null {
  if (!body || typeof body !== "object" || !readCode(body)) return null;

  const error = normalizeError({ status, body, headers });
  const original = (body as { error: Record<string, unknown> }).error;

  return JSON.stringify({
    ...(body as Record<string, unknown>),
    error: {
      ...original,
      code: error.code,
      message: error.message,
      ...(error.field ? { field: error.field } : {}),
      ...(error.requestId ? { requestId: error.requestId } : {}),
      ...(includeDetails && error.details ? { details: error.details } : {}),
    },
  });
}
