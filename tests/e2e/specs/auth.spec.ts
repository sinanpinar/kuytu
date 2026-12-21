import { API_URL, ADMIN_EMAIL, EMAIL_DOMAIN, PASSWORD, expect, registerViaApi, signIn, test, unique } from "../support";

test.describe("authentication", () => {
  /** Reads the development-only code the API echoed back (a production build has no mailbox). */
  async function devCode(page: import("@playwright/test").Page): Promise<string> {
    const note = page.getByTestId("dev-code");
    await expect(note).toBeVisible();
    const match = (await note.innerText()).match(/\d{6}/);
    expect(match, "the dev code must be printed on the code screen").toBeTruthy();
    return match![0];
  }

  test("a visitor can register, land on the account page and sign out", async ({ page }) => {
    const username = unique("e2e_ui");
    const email = `${username}@${EMAIL_DOMAIN}`;

    await page.goto("/register");
    await page.getByLabel("Username").fill(username);
    await page.getByLabel("Email").fill(email);
    await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
    await page.getByLabel("Display name").fill("End to end reader");
    await page.getByLabel("I accept the terms of use").click();
    await page.getByRole("button", { name: "Create account" }).click();

    // Nothing is created until the code from the message is entered (ADR-020).
    await expect(page.getByRole("heading", { level: 1 })).toContainText("Create your account");
    const code = await devCode(page);
    // Entering the last digit submits the form; there is nothing else to click.
    await page.getByLabel("Verification code").fill(code);

    await expect(page).toHaveURL(/\/account/);
    await expect(page.getByText("End to end reader").first()).toBeVisible();

    // The header menu is the only way out; it must sign the session out for real.
    await page.getByRole("button", { name: "Account" }).click();
    await page.getByRole("menuitem", { name: "Sign out", exact: true }).click();
    await expect(page).toHaveURL("/");
    await page.goto("/account");
    await expect(page).toHaveURL(/\/login\?next=%2Faccount/);
  });

  test("a wrong code keeps the sign-up pending and names the problem", async ({ page }) => {
    const username = unique("e2e_ui_code");
    const email = `${username}@${EMAIL_DOMAIN}`;

    await page.goto("/register");
    await page.getByLabel("Username").fill(username);
    await page.getByLabel("Email").fill(email);
    await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
    await page.getByLabel("I accept the terms of use").click();
    await page.getByRole("button", { name: "Create account" }).click();

    const code = await devCode(page);
    const wrong = code === "000000" ? "111111" : "000000";
    await page.getByLabel("Verification code").fill(wrong);

    await expect(
      page.getByRole("alert").filter({ hasText: "That code is not correct" }),
    ).toBeVisible();
    await expect(page).toHaveURL(/\/register/);

    // The address was never confirmed, so it cannot sign in.
    const attempt = await page.request.post(`${API_URL}/api/v1/auth/login`, {
      data: { identifier: email, password: PASSWORD },
    });
    expect(attempt.status()).toBe(401);
  });

  test("a visitor can reset a forgotten password with a code", async ({ page, api }) => {
    const account = await registerViaApi(api, "e2e_reset_ui");
    const newPassword = `${PASSWORD}x1!`;

    await page.goto("/forgot-password");
    await page.getByLabel("Email").fill(account.email);
    await page.getByRole("button", { name: "Send code" }).click();

    const code = await devCode(page);
    await page.getByLabel("Verification code").fill(code);
    await page.getByLabel("New password").fill(newPassword);
    await page.getByRole("button", { name: "Set new password" }).click();

    await expect(page.getByText("Your password has been changed.")).toBeVisible();

    // The new password works and the old one does not.
    const accepted = await page.request.post(`${API_URL}/api/v1/auth/login`, {
      data: { identifier: account.email, password: newPassword },
    });
    expect(accepted.status()).toBe(200);
    const rejected = await page.request.post(`${API_URL}/api/v1/auth/login`, {
      data: { identifier: account.email, password: PASSWORD },
    });
    expect(rejected.status()).toBe(401);
  });

  test("registering with an email that already exists shows a readable error", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_dup");

    await page.goto("/register");
    await page.getByLabel("Username").fill(unique("e2e_dup2"));
    await page.getByLabel("Email").fill(account.email);
    await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
    await page.getByLabel("I accept the terms of use").click();
    await page.getByRole("button", { name: "Create account" }).click();

    // The exact sentence matters: a generic "this action was already completed" left the reader
    // with no idea that the address — not the username — was the problem. One attempt only: the
    // register limiter allows three per minute from the web container's shared address.
    await expect(
      page
        .getByRole("alert")
        .filter({ hasText: "An account with this email address already exists." }),
    ).toBeVisible();
    await expect(page.getByLabel("Email")).toBeFocused();
    await expect(page).toHaveURL(/\/register/);
  });

  test("a wrong password keeps the visitor on the login page with a message", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_wrong");

    await page.goto("/login");
    await page.getByLabel("Email or username").fill(account.email);
    await page.getByLabel("Password", { exact: true }).fill("WrongPassw0rd!");
    await page.getByRole("button", { name: "Sign in", exact: true }).click();

    await expect(
      page.getByText("The email address, username or password is not correct."),
    ).toBeVisible();
    await expect(page).toHaveURL(/\/login/);
  });

  test("a returning user can sign in with a username", async ({ page, api }) => {
    const account = await registerViaApi(api, "e2e_user_login");

    await page.goto("/login");
    await page.getByLabel("Email or username").fill(account.username);
    await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
    await page.getByRole("button", { name: "Sign in", exact: true }).click();

    await expect(page).toHaveURL(/\/account/);
    await page.waitForLoadState("networkidle");
    await expect(page.getByText(account.email).first()).toBeVisible();
  });

  test("a protected page sends a signed-out visitor to login and back", async ({ page, api }) => {
    const account = await registerViaApi(api, "e2e_next");

    await page.goto("/studio");
    await expect(page).toHaveURL(/\/login\?next=%2Fstudio/);

    // `requireUser` redirects from a streamed response: the login tree mounts, and a second render
    // can replace the form right after it. Let the stream settle before typing, or the fill is
    // silently wiped and the click submits an empty form.
    await page.waitForLoadState("networkidle");
    await page.getByLabel("Email or username").fill(account.email);
    await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
    await page.getByRole("button", { name: "Sign in", exact: true }).click();

    await expect(page).toHaveURL(/\/studio$/);
    await expect(page.getByRole("heading", { name: "Author studio" })).toBeVisible();
  });

  test("the session survives an expired access cookie", async ({ page, context, api }) => {
    const account = await registerViaApi(api, "e2e_refresh");
    await signIn(page, account.email);

    await page.goto("/account");
    // `.first()`: during a soft navigation the previous tree can still be in the DOM, so the
    // profile card exists twice for a moment.
    await expect(page.getByText(account.email).first()).toBeVisible();

    // The access cookie is deliberately removed; only the refresh cookie remains. The guard
    // must rotate the session silently instead of sending the visitor to /login.
    await context.clearCookies({ name: "kuytu_at" });
    await page.goto("/account");

    await expect(page).toHaveURL(/\/account/);
    await page.waitForLoadState("networkidle");
    await expect(page.getByText(account.email).first()).toBeVisible();
  });

  test("the session survives a reload", async ({ page, api }) => {
    const account = await registerViaApi(api, "e2e_session");
    await signIn(page, account.email);

    await page.goto("/account");
    await page.waitForLoadState("networkidle");
    await expect(page.getByText(account.email).first()).toBeVisible();

    await page.reload();
    await page.waitForLoadState("networkidle");
    await expect(page.getByText(account.email).first()).toBeVisible();
  });

  test("the header sign-in opens the form in a dialog and closing it goes back", async ({
    page,
  }) => {
    await page.goto("/");
    await page.getByRole("link", { name: "Sign in", exact: true }).click();

    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("heading", { name: "Sign in" })).toBeVisible();
    // The address bar still carries the real, shareable route (ADR-022).
    await expect(page).toHaveURL(/\/login/);

    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(page).toHaveURL("/");
  });

  test("inside the dialog, switching screens swaps it instead of stacking a second one", async ({
    page,
  }) => {
    await page.goto("/stories");
    await page.getByRole("link", { name: "Sign in", exact: true }).click();

    const dialog = page.getByRole("dialog");
    await expect(dialog).toHaveCount(1);
    await expect(dialog.getByRole("heading", { name: "Sign in" })).toBeVisible();

    // `?next=` is carried so the reader still lands where they were going (ADR-026).
    await dialog.getByRole("button", { name: "Create account" }).click();

    await expect(page).toHaveURL(/\/register/);
    // Still exactly one dialog: the login one closed as the register one opened.
    await expect(page.getByRole("dialog")).toHaveCount(1);
    await expect(
      page.getByRole("dialog").getByRole("heading", { name: "Create your account" }),
    ).toBeVisible();

    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    // Closing returns to the page the reader came from, not to /login.
    await expect(page).toHaveURL(/\/stories/);
  });

  test("on a full auth page, switching screens loads the page instead of a dialog", async ({
    page,
  }) => {
    await page.goto("/login");
    await page.getByRole("button", { name: "Create account" }).click();

    // A real navigation: the register page, no dialog on top of the login page (ADR-026).
    await expect(page).toHaveURL(/\/register$/);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 1, name: "Create your account" })).toBeVisible();

    await page.getByRole("button", { name: "Sign in" }).click();
    await expect(page).toHaveURL(/\/login$/);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 1, name: "Sign in" })).toBeVisible();

    // The password reset hop behaves the same way.
    await page.getByRole("button", { name: "Forgot your password?" }).click();
    await expect(page).toHaveURL(/\/forgot-password$/);
    await expect(page.getByRole("dialog")).toHaveCount(0);
  });

  test("the choice of screen keeps ?next= when starting from a full page", async ({ page }) => {
    await page.goto("/login?next=%2Fstudio");
    await page.getByRole("button", { name: "Create account" }).click();

    await expect(page).toHaveURL(/\/register\?next=%2Fstudio$/);
  });

  test("the api base url is a compose service", async () => {
    expect(API_URL).toContain("//api");
    expect(ADMIN_EMAIL).toContain("@");
  });
});
