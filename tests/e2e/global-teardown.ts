import { readFileSync } from "node:fs";

/** Restores the e-mail settings captured by `global-setup`, so the stack is left as found. */
const API_URL = process.env.API_URL;
const ADMIN_EMAIL = process.env.E2E_ADMIN_EMAIL;
const ADMIN_PASSWORD = process.env.E2E_ADMIN_PASSWORD;
const STATE_FILE =
  process.env.E2E_SETTINGS_STATE ?? "/test-results/e2e-settings.json";
const SMTP_STATE_FILE = STATE_FILE.replace(/\.json$/, "-smtp.json");
const UMAMI_STATE_FILE = STATE_FILE.replace(/\.json$/, "-umami.json");

export default async function globalTeardown(): Promise<void> {
  let previous: Record<string, string | null>;
  try {
    previous = JSON.parse(readFileSync(STATE_FILE, "utf8")) as Record<
      string,
      string | null
    >;
  } catch {
    return; // setup never wrote the file: there is nothing to restore
  }
  if (!API_URL || !ADMIN_EMAIL || !ADMIN_PASSWORD) return;

  const login = await fetch(`${API_URL}/api/v1/auth/login`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ identifier: ADMIN_EMAIL, password: ADMIN_PASSWORD }),
  });
  if (!login.ok) return;
  const { access_token: token } = (await login.json()) as {
    access_token?: string;
  };
  if (!token) return;

  let smtpWasEnabled = false;
  try {
    const state = JSON.parse(readFileSync(SMTP_STATE_FILE, "utf8")) as {
      smtp_enabled?: boolean;
    };
    smtpWasEnabled = state.smtp_enabled === true;
  } catch {
    // No captured relay state: leaving it disabled is the safe outcome.
  }

  if (smtpWasEnabled) {
    await fetch(`${API_URL}/api/v1/admin/integrations/smtp`, {
      method: "PUT",
      headers: {
        "content-type": "application/json",
        authorization: `Bearer ${token}`,
      },
      body: JSON.stringify({ enabled: true }),
    });
  }

  // The tracker is put back exactly as it was found: a suite must not leave a dummy website id
  // switched on in a stack somebody is browsing.
  try {
    const umami = JSON.parse(readFileSync(UMAMI_STATE_FILE, "utf8")) as {
      enabled: boolean;
      base_url: string | null;
      website_id: string | null;
      collect_url: string | null;
    };
    await fetch(`${API_URL}/api/v1/admin/integrations/umami`, {
      method: "PUT",
      headers: {
        "content-type": "application/json",
        authorization: `Bearer ${token}`,
      },
      body: JSON.stringify({
        enabled: umami.enabled,
        base_url: umami.base_url,
        website_id: umami.website_id ?? "",
        collect_url: umami.collect_url ?? "",
      }),
    });
  } catch {
    // No captured analytics state: the integration is left alone rather than guessed at.
  }

  await fetch(`${API_URL}/api/v1/admin/settings`, {
    method: "PUT",
    headers: {
      "content-type": "application/json",
      authorization: `Bearer ${token}`,
    },
    // `null` resets a key to its documented default; a string writes the captured value.
    body: JSON.stringify({ values: previous }),
  });
}
