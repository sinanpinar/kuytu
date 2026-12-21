import type { components } from "@/lib/api/types";
import type {
  LoginValues,
  ProfileValues,
  RegisterValues,
  ResetPasswordValues,
} from "@/lib/auth/schemas";
import { messageForCode } from "@/lib/errors";
import { LEGAL_DOCUMENTS } from "@/lib/legal/config";

export type SessionUser = components["schemas"]["UserResponseDto"];

export type AuthFailure = {
  ok: false;
  code: string;
  /** English copy from `messages/en.ts` (never the backend message). */
  message: string;
  /** Request field the failure belongs to, when the backend names one. */
  field?: string;
  retryAfter?: number;
  requestId?: string;
};

type AuthSuccess<T> = { ok: true; data: T };
export type AuthResult<T> = AuthSuccess<T> | AuthFailure;

function failure(code: string, retryAfter?: number): AuthFailure {
  return {
    ok: false,
    code,
    message: messageForCode(code),
    ...(retryAfter !== undefined ? { retryAfter } : {}),
  };
}

/**
 * Client calls for the auth surface. Login/register/logout/me go to the BFF; password reset and
 * profile updates go through the same-origin tunnel. Every failure is normalised to English
 * copy keyed by `code`, and `Retry-After` is surfaced for the rate-limit countdown.
 */
async function request<T>(input: string, init?: RequestInit): Promise<AuthResult<T>> {
  let response: Response;

  try {
    response = await fetch(input, {
      ...init,
      credentials: "same-origin",
      cache: "no-store",
      headers: {
        accept: "application/json",
        ...(init?.body ? { "content-type": "application/json" } : {}),
        ...init?.headers,
      },
    });
  } catch {
    return failure("CLIENT_NETWORK");
  }

  if (response.status === 204) {
    return { ok: true, data: null as T };
  }

  const body: unknown = await response.json().catch(() => null);

  if (!response.ok) {
    const parsed = body as {
      error?: { code?: string; message?: string; field?: string; requestId?: string };
    } | null;
    const code = parsed?.error?.code ?? "CLIENT_UNEXPECTED";
    const field = parsed?.error?.field;
    const retryAfterRaw = response.headers.get("retry-after");
    const retryAfter = retryAfterRaw ? Number.parseInt(retryAfterRaw, 10) : undefined;

    return {
      ok: false,
      code,
      // Always our copy: the backend's own sentence is never rendered.
      message: messageForCode(code),
      ...(field ? { field } : {}),
      ...(retryAfter !== undefined && Number.isFinite(retryAfter) ? { retryAfter } : {}),
      ...(parsed?.error?.requestId ? { requestId: parsed.error.requestId } : {}),
    };
  }

  return { ok: true, data: body as T };
}

export async function loginWithPassword(
  values: LoginValues,
): Promise<AuthResult<{ user: SessionUser }>> {
  return request<{ user: SessionUser }>("/api/auth/login", {
    method: "POST",
    body: JSON.stringify(values),
    credentials: "same-origin",
  });
}

export type CodeChallenge = {
  sent: boolean;
  expires_in_minutes: number;
  attempts_left: number;
  /** Development only: production mails the code and never echoes it (ADR-023). */
  verification_code?: string | null;
};

export type RegistrationStarted = CodeChallenge & {
  registration_id: string;
  email: string;
};

/**
 * Step 1 of a sign-up. Nothing is created yet: the response carries the pending id and, outside
 * production, the code that finishes the flow.
 */
export async function startRegistration(
  values: RegisterValues,
): Promise<AuthResult<RegistrationStarted>> {
  const { display_name: displayName, ...rest } = values;
  return request<RegistrationStarted>("/api/auth/register", {
    method: "POST",
    body: JSON.stringify({
      ...rest,
      // The version is sent explicitly so the stored acceptance names the document the reader
      // actually saw; the backend falls back to its own default when the field is absent.
      terms_version: LEGAL_DOCUMENTS.version,
      ...(displayName ? { display_name: displayName } : {}),
    }),
  });
}

/** Step 2: the code proves the address, and only then does the account exist. */
export async function confirmRegistration(values: {
  registration_id: string;
  code: string;
}): Promise<AuthResult<{ user: SessionUser }>> {
  return request<{ user: SessionUser }>("/api/auth/register/confirm", {
    method: "POST",
    body: JSON.stringify(values),
  });
}

export async function resendRegistrationCode(
  registrationId: string,
): Promise<AuthResult<CodeChallenge>> {
  return request<CodeChallenge>("/api/proxy/api/v1/auth/register/resend-code", {
    method: "POST",
    body: JSON.stringify({ registration_id: registrationId }),
  });
}

export async function logoutCurrentSession(): Promise<AuthResult<{ ok: boolean }>> {
  return request<{ ok: boolean }>("/api/auth/logout", { method: "POST" });
}

export async function logoutAllSessions(): Promise<AuthResult<{ ok: boolean }>> {
  return request<{ ok: boolean }>("/api/auth/logout-all", { method: "POST" });
}

/** `null` means "not signed in" — the BFF answers 204 for an anonymous visitor. */
export async function fetchSession(): Promise<AuthResult<{ user: SessionUser } | null>> {
  return request<{ user: SessionUser } | null>("/api/auth/me");
}

/** Mails a reset code. The answer is the same whether or not the address exists. */
export async function requestPasswordResetCode(email: string): Promise<AuthResult<CodeChallenge>> {
  return request<CodeChallenge>("/api/proxy/api/v1/auth/request-password-reset", {
    method: "POST",
    body: JSON.stringify({ email }),
  });
}

/** Sets the new password from the mailed code; every session is closed by the backend. */
export async function resetPasswordWithCode(
  values: ResetPasswordValues,
): Promise<AuthResult<{ message: string }>> {
  return request<{ message: string }>("/api/proxy/api/v1/auth/reset-password", {
    method: "POST",
    body: JSON.stringify(values),
  });
}

/** Changes the password and returns the rotated session (the BFF owns the cookies). */
export async function changePassword(values: {
  current_password: string;
  new_password: string;
}): Promise<AuthResult<{ user: SessionUser }>> {
  return request<{ user: SessionUser }>("/api/auth/change-password", {
    method: "POST",
    body: JSON.stringify(values),
  });
}

/** Mails a code to the new address; the account keeps the old one until it is confirmed. */
export async function requestEmailChange(values: {
  new_email: string;
  current_password: string;
}): Promise<AuthResult<CodeChallenge>> {
  return request<CodeChallenge>("/api/proxy/api/v1/auth/change-email", {
    method: "POST",
    body: JSON.stringify(values),
  });
}

/** Applies the pending address once its code matched. */
export async function confirmEmailChange(code: string): Promise<AuthResult<SessionUser>> {
  return request<SessionUser>("/api/proxy/api/v1/auth/change-email/confirm", {
    method: "POST",
    body: JSON.stringify({ code }),
  });
}

export async function updateProfile(values: ProfileValues): Promise<AuthResult<SessionUser>> {
  return request<SessionUser>("/api/proxy/api/v1/users/me", {
    method: "PATCH",
    body: JSON.stringify(values),
  });
}

/** What the backend answers to an accepted deletion request (ADR-030). */
export type AccountDeletionResult = {
  deleted: boolean;
  /** ISO timestamp when the account stops existing. */
  grace_ends_at: string;
  /** The balance that stays with the account: never transferred, never refunded. */
  coin_balance: number;
};

/**
 * Ask for the account to be closed.
 *
 * The password and the confirmation word are both required by the backend; the response reports
 * the grace deadline and the coin balance so the screen can be honest about what happens next.
 */
export async function deleteAccount(values: {
  password: string;
  confirm: string;
}): Promise<AuthResult<AccountDeletionResult>> {
  return request<AccountDeletionResult>("/api/proxy/api/v1/users/me", {
    method: "DELETE",
    body: JSON.stringify(values),
  });
}
