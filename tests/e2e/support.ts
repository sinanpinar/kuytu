import {
  expect,
  test as base,
  type APIRequestContext,
  type Page,
} from "@playwright/test";

/**
 * Shared helpers for the browser suite.
 *
 * Setup data (accounts, published stories, roles) is created through the public HTTP API so a
 * test starts from a known state; everything the test *asserts on* goes through the UI.
 */
function required(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} must be set for the browser suite`);
  return value;
}

export const BASE_URL = required("BASE_URL");
export const API_URL = required("API_URL");
export const ADMIN_EMAIL = required("E2E_ADMIN_EMAIL");
export const ADMIN_PASSWORD = required("E2E_ADMIN_PASSWORD");
export const PASSWORD = required("E2E_PASSWORD");
export const EMAIL_DOMAIN = required("E2E_EMAIL_DOMAIN");

export function unique(label = "e2e"): string {
  return `${label}_${Math.random().toString(36).slice(2, 12)}`;
}

/**
 * The page's own content region — scope assertions that describe *the page* to it.
 *
 * `#main-content` is the single `<main>` that `app/(site)/layout.tsx` renders. A page-wide locator
 * (`page.getByLabel("Status")`, `page.getByText(/… of …/)`) can resolve to two elements even though
 * the rendered page holds one: on CI the second match sits beside `<main>` in the document, not in
 * it (2026-11-30, `pages.spec.ts` 482 and 587), and Playwright's strict mode then refuses to act.
 * Locally the duplicate never appeared — unthrottled, and at 20× CPU with a slow network.
 *
 * Dropdown *options* stay page-wide on purpose: the select renders its list in a portal at the end
 * of `<body>`, outside `<main>`.
 */
export function pageContent(page: Page) {
  return page.locator("#main-content");
}

export type Account = {
  id: number;
  username: string;
  email: string;
  token: string;
};

/**
 * The suite shares one client IP with the API's rate limiter (3 registers and 5 logins per
 * minute by default). The limits are product behaviour and stay untouched; these helpers simply
 * wait a window out instead of turning the limiter into a flaky failure.
 */
const RATE_LIMIT_WAIT_CAP_SECONDS = 35;

async function waitForRateLimitWindow(
  resetHeader: string | undefined,
): Promise<void> {
  const reset = Number.parseInt(resetHeader ?? "30", 10);
  const seconds = Math.min(
    Number.isFinite(reset) ? reset + 1 : 31,
    RATE_LIMIT_WAIT_CAP_SECONDS,
  );
  await new Promise((resolve) => setTimeout(resolve, seconds * 1000));
}

function isRateLimited(status: number, body: string): boolean {
  return status === 429 || body.includes("RATE_LIMITED");
}

/**
 * Register one account through both steps, waiting out the limiter when it answers 429.
 *
 * The API creates nothing until the mailed code is confirmed (ADR-020). Outside production the
 * start response carries the code, which is what lets the suite finish a sign-up without a
 * mailbox; the UI spec covers the real two-step form.
 */
export async function registerViaApi(
  api: APIRequestContext,
  prefix = "e2e_user",
): Promise<Account> {
  const username = unique(prefix);
  const email = `${username}@${EMAIL_DOMAIN}`;

  for (let attempt = 0; attempt < 3; attempt += 1) {
    const response = await api.post("/api/v1/auth/register", {
      data: {
        username,
        email,
        password: PASSWORD,
        accept_terms: true,
        display_name: username,
      },
    });
    if (response.status() === 202) {
      const pending = (await response.json()) as {
        registration_id: string;
        verification_code?: string | null;
      };
      expect(
        pending.verification_code,
        "a development start response must carry the code",
      ).toBeTruthy();

      const confirmed = await api.post("/api/v1/auth/register/confirm", {
        data: {
          registration_id: pending.registration_id,
          code: pending.verification_code,
        },
      });
      const text = await confirmed.text();
      expect(confirmed.status(), text).toBe(201);
      const body = await confirmed.json();
      return { id: body.user.id, username, email, token: body.access_token };
    }

    const text = await response.text();
    if (!isRateLimited(response.status(), text))
      expect(response.ok(), text).toBeTruthy();
    await waitForRateLimitWindow(response.headers()["x-ratelimit-reset"]);
  }

  throw new Error(
    `Could not register ${email}: still rate limited after three attempts.`,
  );
}

export async function loginViaApi(
  api: APIRequestContext,
  email: string,
  password = PASSWORD,
) {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    const response = await api.post("/api/v1/auth/login", {
      data: { email, password },
    });
    if (response.ok()) {
      return (await response.json()) as {
        access_token: string;
        user: { id: number; role: string };
      };
    }

    const text = await response.text();
    if (!isRateLimited(response.status(), text))
      expect(response.ok(), text).toBeTruthy();
    await waitForRateLimitWindow(response.headers()["x-ratelimit-reset"]);
  }

  throw new Error(
    `Could not sign in ${email}: still rate limited after three attempts.`,
  );
}

/** Create a story with one chapter, submit it and publish it (moderation flow via API). */
export async function publishStoryViaApi(
  api: APIRequestContext,
  authorToken: string,
  adminToken: string,
  title: string,
  chapterContent = "The first chapter of an end-to-end test story.",
  tagIds: number[] = [],
) {
  const headers = { Authorization: `Bearer ${authorToken}` };
  const story = await (
    await api.post("/api/v1/stories", {
      headers,
      data: {
        title,
        description: "Written by the end-to-end suite.",
        ...(tagIds.length > 0 ? { tag_ids: tagIds } : {}),
      },
    })
  ).json();
  const chapter = await (
    await api.post(`/api/v1/stories/${story.id}/chapters`, {
      headers,
      data: { title: `${title} — chapter 1`, content: chapterContent },
    })
  ).json();
  expect(
    (await api.post(`/api/v1/stories/${story.id}/submit`, { headers })).ok(),
  ).toBeTruthy();

  const approved = await api.post(
    `/api/v1/moderation/queue/${story.id}/approve`,
    {
      headers: { Authorization: `Bearer ${adminToken}` },
    },
  );
  expect(approved.ok(), await approved.text()).toBeTruthy();
  return { story, chapter };
}

export async function setRoleViaApi(
  api: APIRequestContext,
  adminToken: string,
  userId: number,
  role: string,
) {
  const response = await api.patch(`/api/v1/admin/users/${userId}/role`, {
    headers: { Authorization: `Bearer ${adminToken}` },
    data: { role },
  });
  expect(response.ok(), await response.text()).toBeTruthy();
}

/** One pending coin order, created through the documented checkout (the admin list's fixture). */
export async function createOrderViaApi(api: APIRequestContext, token: string, coins = 100) {
  const response = await api.post("/api/v1/orders", {
    headers: { Authorization: `Bearer ${token}` },
    data: {
      order_type: "coin_purchase",
      coins,
      idempotency_key: `e2e-${Date.now()}-${Math.random().toString(16).slice(2)}`,
    },
  });
  expect(response.ok(), await response.text()).toBeTruthy();
  return (await response.json()) as { order: { id: number } };
}

/** Give an account coins so a paid flow can be exercised from the UI. */
export async function fundWalletViaApi(
  api: APIRequestContext,
  adminToken: string,
  userId: number,
  amount = 100,
) {
  const response = await api.post(`/api/v1/admin/wallets/${userId}/adjust`, {
    headers: { Authorization: `Bearer ${adminToken}` },
    data: { amount, reason: "e2e AI story generation" },
  });
  expect(response.ok(), await response.text()).toBeTruthy();
}

/**
 * The `SectionCard` a page renders under `title`.
 *
 * Every titled surface in the product is one `data-slot="card"` with an `h2` header, so a bare
 * `getByText("50 coins")` can match the same string in a card *and* in a plan price next to it —
 * Playwright's strict mode then fails the assertion for ambiguity rather than for a wrong value.
 * Scoping through the card's own heading keeps the assertion as strong as it was meant to be.
 */
export function cardByTitle(page: Page, title: string) {
  return page
    .locator('[data-slot="card"]')
    .filter({ has: page.getByRole("heading", { name: title, exact: true }) });
}

/** `/story/{id}/{slug}` needs the slug the app derives from the title. */
export function slugify(value: string): string {
  return value
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 200);
}

/**
 * Fill an input once the page has finished hydrating.
 *
 * Next.js streams the shell first and swaps in the resolved content, so for ~100 ms a freshly
 * loaded page can hold **two** copies of the same server-rendered fragment — one React has adopted
 * and one still detached under `<body>` (measured on `/wallet/buy-coins`, 2026-11-11). A plain
 * `locator.fill()` resolves at one instant and therefore fails intermittently with a strict-mode
 * violation that says nothing about the product.
 *
 * Waiting for *exactly one* match is the honest condition: it is stable as soon as the swap is
 * done, and it still fails loudly if a duplicate ever becomes permanent.
 */
export async function fillAfterHydration(
  page: Page,
  selector: string,
  value: string,
): Promise<void> {
  const field = page.locator(selector);
  await expect(async () => {
    await expect(field).toHaveCount(1);
    await field.fill(value);
    await expect(field).toHaveValue(value);
  }).toPass({ timeout: 20_000 });
}

/**
 * Register through the real sign-up form — both steps (ADR-020).
 *
 * The code step reads the development-only code the API echoes back, because a production build
 * has no mailbox to read it from (ADR-023). Entering the last digit submits the form, so no extra
 * click is needed.
 */
export async function registerViaUi(
  page: Page,
  options: { displayName?: string } = {},
): Promise<{ username: string; email: string }> {
  const username = unique("e2e_ui");
  const email = `${username}@${EMAIL_DOMAIN}`;

  await page.goto("/register");
  const usernameInput = page.getByLabel("Username");
  await expect(async () => {
    await usernameInput.fill(username);
    await expect(usernameInput).toHaveValue(username);
  }).toPass({ timeout: 20_000 });

  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  if (options.displayName) await page.getByLabel("Display name").fill(options.displayName);
  await page.getByLabel("I accept the terms of use").click();
  await page.getByRole("button", { name: "Create account" }).click();

  const note = page.getByTestId("dev-code");
  await expect(note).toBeVisible();
  const code = (await note.innerText()).match(/\d{6}/)?.[0];
  expect(code, "the dev code must be printed on the code screen").toBeTruthy();
  await page.getByLabel("Verification code").fill(code!);

  await expect(page).toHaveURL(/\/account/);
  return { username, email };
}

/**
 * Sign in through the real login form and wait for the redirect away from `/login`.
 *
 * The login limiter allows 5 attempts per minute per IP; the suite shares one IP, so when the
 * form answers "Too many attempts" the helper waits a window out and submits the same form
 * again — re-navigating would hit the proxy, whose session rotation can clear cookies the retry
 * still needs. Everything the test asserts on still goes through the UI.
 */
export async function signIn(
  page: Page,
  identifier: string,
  password = PASSWORD,
) {
  await page.goto("/login");
  // The form is server-rendered, so a fill that lands before hydration is silently reset by the
  // client render. Assert the value stuck before submitting.
  const identifierInput = page.getByLabel("Email or username");
  await expect(async () => {
    await identifierInput.fill(identifier);
    await expect(identifierInput).toHaveValue(identifier);
  }).toPass({ timeout: 20_000 });

  for (let attempt = 0; attempt < 3; attempt += 1) {
    await page.getByLabel("Password", { exact: true }).fill(password);
    await page.getByRole("button", { name: "Sign in", exact: true }).click();

    const outcome = await Promise.race([
      page
        .waitForURL((url) => !url.pathname.startsWith("/login"), {
          timeout: 15_000,
        })
        .then(() => "signed-in" as const)
        .catch(() => "timeout" as const),
      page
        .getByText(/too many (attempts|requests)/i)
        .first()
        .waitFor({ state: "visible", timeout: 15_000 })
        .then(() => "rate-limited" as const)
        .catch(() => "idle" as const),
    ]);

    if (outcome === "signed-in") {
      // Next streams the shell before the page tree settles; wait for the stream to finish so
      // assertions do not race a prefetch/streaming placeholder.
      await page.waitForLoadState("networkidle");
      return;
    }
    if (outcome !== "rate-limited") {
      throw new Error(`Signing in as ${identifier} did not leave /login.`);
    }
    // Wait the window out, then submit the same form again (no navigation).
    await page.waitForTimeout(31_000);
    await expect(
      page.getByRole("button", { name: "Sign in", exact: true }),
    ).toBeEnabled();
  }

  throw new Error(
    `Could not sign in ${identifier}: still rate limited after three attempts.`,
  );
}

/**
 * `test` adds one convenience on top of the stock fixtures: `api` is a request context
 * pointed at the backend, so setup calls skip the web tier and never depend on cookie
 * handling (`request` is bound to the web base URL).
 */
export const test = base.extend<{ api: APIRequestContext }>({
  api: async ({ playwright }, use) => {
    const context = await playwright.request.newContext({ baseURL: API_URL });
    await use(context);
    await context.dispose();
  },
});

export { expect };
