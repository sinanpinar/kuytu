import { PASSWORD, expect, registerViaApi, signIn, test, unique } from "../support";

test.describe("account actions", () => {
  test("an author can update the profile and manage the blocklist", async ({ page, api }) => {
    const account = await registerViaApi(api, "e2e_account_actions");
    const target = await registerViaApi(api, "e2e_account_target");
    const displayName = unique("e2e_display");

    await signIn(page, account.email);

    await page.goto("/account/settings");
    const displayInput = page.getByLabel("Display name");
    // Wait for hydration before typing: a fill that races the client render appends to the
    // server-rendered value instead of replacing it, and the saved name would be doubled.
    await expect(displayInput).toHaveValue(account.username);
    await displayInput.fill(displayName);
    await page.getByRole("button", { name: "Save changes" }).click();
    await expect(page.getByText("Your profile has been updated.")).toBeVisible();
    await page.reload();
    await expect(page.getByLabel("Display name")).toHaveValue(displayName);

    await page.goto("/account/blocked");
    await page.getByLabel("User id").fill(String(target.id));
    await page.getByRole("button", { name: "Block user" }).click();
    await expect(page.getByText(`#${target.id}`)).toBeVisible();
    await page.getByRole("button", { name: "Unblock" }).click();
    await expect(page.getByText("No blocked users")).toBeVisible();
  });

  test("the account page changes the password and then the email address", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_account_security");
    const newPassword = `${PASSWORD}x1!`;
    const newEmail = `${unique("e2e_moved")}@${account.email.split("@")[1]}`;

    await signIn(page, account.email);
    // The 2026-11-07 split moved profile, password and e-mail to the settings page; `/account`
    // is a read-only overview and no longer carries these controls.
    await page.goto("/account/settings");
    await page.getByRole("button", { name: "Change password" }).click();
    await page.getByLabel("Current password").fill(PASSWORD);
    await page.getByLabel("New password", { exact: true }).fill(newPassword);
    await page.getByLabel("Repeat the new password").fill(newPassword);
    await page.getByRole("button", { name: "Save new password" }).click();
    await expect(page.getByText("Your password has been changed.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Change password" })).toBeVisible();

    // Email: the code goes to the new address and only then does the account change.
    await page.getByRole("button", { name: "Change email" }).click();
    await page.getByLabel("New email address").fill(newEmail);
    await page.getByLabel("Current password").fill(newPassword);
    await page.getByRole("button", { name: "Send code to new address" }).click();

    const note = page.getByTestId("dev-code");
    await expect(note).toBeVisible();
    const code = (await note.innerText()).match(/\d{6}/)?.[0];
    expect(code).toBeTruthy();

    // Still the old address until the code is entered; the last digit submits the dialog.
    await page.getByLabel("Verification code").fill(code!);
    await expect(page.getByText("Your email address has been updated.")).toBeVisible();

    // A fresh document proves the change persisted. The address is only rendered as text on the
    // overview page (`/account/settings` shows buttons, not the current value).
    await page.goto("/account");
    // `.first()`: the shell can render the profile card twice while the client tree settles.
    await expect(page.getByText(newEmail).first()).toBeVisible();
  });
});
