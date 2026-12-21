import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

/**
 * Settings the browser suite needs for the duration of the run, restored by `global-teardown`.
 *
 * A browser test cannot read a mailbox, so the SMTP integration is switched **off**: that is the
 * one state where the API echoes the code in its response (ADR-023), so the suite can finish a
 * sign-up without a relay and without a provider quota deciding whether it runs. The relay is
 * its own integration since ADR-056, so it is toggled through its own endpoint.
 *
 * - `EMAIL_VERIFICATION_REQUIRED`: legacy accounts must not block unrelated write paths.
 * - `RATE_LIMIT_GENERAL_PER_MINUTE`: the whole suite shares one IP and prefetching multiplies the
 *   `/users/me` calls a page makes, so the production default (60/min) throttles a long run and a
 *   throttled `/users/me` renders the account error card. The limiter itself is covered by the API
 *   suite, which clears its buckets per test.
 */
const KEYS = [
  "EMAIL_VERIFICATION_REQUIRED",
  "RATE_LIMIT_GENERAL_PER_MINUTE",
] as const;
const API_URL = process.env.API_URL;
const ADMIN_EMAIL = process.env.E2E_ADMIN_EMAIL;
const ADMIN_PASSWORD = process.env.E2E_ADMIN_PASSWORD;
const STATE_FILE =
  process.env.E2E_SETTINGS_STATE ?? "/test-results/e2e-settings.json";

/**
 * The login bucket is 5 per minute per IP and this suite shares one, so a run that starts right
 * after the API suite (which logs in on every scenario) can arrive with the window already spent.
 * A browser suite that fails on that would be reporting the limiter instead of the product, so a
 * 429 is waited out and retried rather than thrown (ADR-077).
 */
const LOGIN_ATTEMPTS = 4;
const LOGIN_WAIT_MS = 20_000;

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function adminToken(): Promise<string> {
  if (!API_URL || !ADMIN_EMAIL || !ADMIN_PASSWORD) {
    throw new Error(
      "API_URL, E2E_ADMIN_EMAIL and E2E_ADMIN_PASSWORD must be set",
    );
  }
  let last = "";
  for (let attempt = 1; attempt <= LOGIN_ATTEMPTS; attempt += 1) {
    const response = await fetch(`${API_URL}/api/v1/auth/login`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        identifier: ADMIN_EMAIL,
        password: ADMIN_PASSWORD,
      }),
    });
    if (response.ok) {
      const body = (await response.json()) as { access_token?: string };
      if (!body.access_token)
        throw new Error("Admin login returned no access token");
      return body.access_token;
    }
    last = `${response.status}: ${await response.text()}`;
    if (response.status !== 429 || attempt === LOGIN_ATTEMPTS) break;
    const after = Number(response.headers.get("retry-after") ?? 0);
    await sleep(after > 0 ? after * 1000 : LOGIN_WAIT_MS);
  }
  throw new Error(`Admin login failed with ${last}`);
}

async function writeSettings(
  token: string,
  values: Record<string, string>,
): Promise<void> {
  const response = await fetch(`${API_URL}/api/v1/admin/settings`, {
    method: "PUT",
    headers: {
      "content-type": "application/json",
      authorization: `Bearer ${token}`,
    },
    body: JSON.stringify({ values }),
  });
  if (!response.ok) {
    throw new Error(
      `Settings update failed with ${response.status}: ${await response.text()}`,
    );
  }
}

async function setSmtpEnabled(token: string, enabled: boolean): Promise<void> {
  const response = await fetch(`${API_URL}/api/v1/admin/integrations/smtp`, {
    method: "PUT",
    headers: {
      "content-type": "application/json",
      authorization: `Bearer ${token}`,
    },
    body: JSON.stringify({ enabled }),
  });
  if (!response.ok) {
    throw new Error(
      `SMTP update failed with ${response.status}: ${await response.text()}`,
    );
  }
}

/**
 * Enable the analytics tracker with a throw-away website id.
 *
 * The content security policy is built from this saved row, so a suite that left the integration
 * off would be asserting a policy that has no third-party origin in it at all — the exact bug
 * ADR-083 fixed would pass unnoticed. The id is a dummy: the tracker runs, the beacon is sent to
 * the real collection host, and the dashboard discards a website it does not know.
 */
async function enableAnalytics(token: string): Promise<void> {
  const response = await fetch(`${API_URL}/api/v1/admin/integrations/umami`, {
    method: "PUT",
    headers: {
      "content-type": "application/json",
      authorization: `Bearer ${token}`,
    },
    body: JSON.stringify({
      enabled: true,
      base_url: "https://cloud.umami.is",
      website_id: "00000000-0000-4000-8000-000000000000",
      collect_url: "",
    }),
  });
  if (!response.ok) {
    throw new Error(
      `Analytics update failed with ${response.status}: ${await response.text()}`,
    );
  }
}

export default async function globalSetup(): Promise<void> {
  const token = await adminToken();

  const current = await fetch(`${API_URL}/api/v1/admin/settings`, {
    headers: { authorization: `Bearer ${token}` },
  });
  if (!current.ok)
    throw new Error(`Settings read failed with ${current.status}`);
  const payload = (await current.json()) as {
    settings: { key: string; value: string | null }[];
  };
  const previous: Record<string, string | null> = {};
  for (const item of payload.settings) {
    if ((KEYS as readonly string[]).includes(item.key))
      previous[item.key] = item.value;
  }

  const integrations = await fetch(`${API_URL}/api/v1/admin/integrations`, {
    headers: { authorization: `Bearer ${token}` },
  });
  if (!integrations.ok)
    throw new Error(`Integrations read failed with ${integrations.status}`);
  const list = (await integrations.json()) as {
    service: string;
    enabled: boolean;
    base_url: string | null;
    website_id: string | null;
    collect_url: string | null;
  }[];
  const smtp = list.find((item) => item.service === "smtp");
  if (!smtp) throw new Error("The API did not report an smtp integration");
  writeFileSync(
    STATE_FILE.replace(/\.json$/, "-smtp.json"),
    JSON.stringify({ smtp_enabled: smtp.enabled }),
    "utf8",
  );

  const umami = list.find((item) => item.service === "umami");
  if (!umami) throw new Error("The API did not report an umami integration");
  writeFileSync(
    STATE_FILE.replace(/\.json$/, "-umami.json"),
    JSON.stringify({
      enabled: umami.enabled,
      base_url: umami.base_url,
      website_id: umami.website_id,
      collect_url: umami.collect_url,
    }),
    "utf8",
  );

  mkdirSync(dirname(STATE_FILE), { recursive: true });
  writeFileSync(STATE_FILE, JSON.stringify(previous), "utf8");

  await setSmtpEnabled(token, false);
  await enableAnalytics(token);
  await writeSettings(token, {
    EMAIL_VERIFICATION_REQUIRED: "false",
    RATE_LIMIT_GENERAL_PER_MINUTE: "600",
  });
}
