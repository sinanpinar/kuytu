import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  expect,
  registerViaApi,
  signIn,
  test,
} from "../support";

/**
 * The admin account directory (ADR-035).
 *
 * Before this page existed a role change or a wallet adjustment could only be reached by keying a
 * numeric id into the URL. The browser test proves the entry point: an admin searches, sees the
 * account, and the row opens the account page.
 */
test.describe("admin user directory", () => {
  test("an admin can find an account and open it", async ({ page, api }) => {
    const account = await registerViaApi(api, "e2e_diruser");
    // The admin has its own password; CI generates E2E_ADMIN_PASSWORD and E2E_PASSWORD
    // independently, so omitting it only works on a local .env where the two happen to match.
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);

    await page.goto("/admin/users");
    await expect(page.getByRole("heading", { name: "Users", exact: true })).toBeVisible();

    await page.getByPlaceholder("Username, e-mail or display name").fill(account.username);
    await page.getByRole("button", { name: "Filter" }).click();

    // The search is a server round-trip: wait for the filtered list to show the account.
    // The table and the phone card list both render the row, so take the first match.
    await expect(page.getByText(`@${account.username}`).first()).toBeVisible();

    await page.getByRole("link", { name: "Open" }).first().click();
    await expect(page).toHaveURL(new RegExp(`/admin/users/${account.id}$`));
    await expect(page.getByText(account.email).first()).toBeVisible();
  });

  test("a reader cannot reach the directory", async ({ page, api }) => {
    const reader = await registerViaApi(api, "e2e_dirreader");
    await signIn(page, reader.email);

    const response = await page.goto("/admin/users");
    // The proxy gate answers a real 404 for a non-admin, not a half-rendered staff shell.
    expect(response?.status()).toBe(404);
  });
});
