import { PASSWORD, expect, registerViaApi, signIn, test } from "../support";

/**
 * The account self-service surface (ADR-030).
 *
 * The API suite owns the rules (export scope, password + word, session revocation, the sweep).
 * What only a browser can prove is the part a reader actually touches: both controls exist on
 * the page, the download arrives as a file, and the deletion dialog refuses to submit until the
 * confirmation word is typed.
 */
test.describe("account self-service", () => {
  test("the data export downloads a JSON file", async ({ page, api }) => {
    const account = await registerViaApi(api, "e2e_export_ui");
    await signIn(page, account.email);

    await page.goto("/account/settings");
    await expect(page.getByRole("heading", { name: "Your data" })).toBeVisible();

    const download = page.waitForEvent("download");
    await page.getByRole("button", { name: "Download my data" }).click();
    const file = await download;

    expect(file.suggestedFilename()).toMatch(/^kuytu-account-\d+-\d{8}\.json$/);
  });

  test("the deletion dialog needs the word before it can submit", async ({ page, api }) => {
    const account = await registerViaApi(api, "e2e_delete_ui");
    await signIn(page, account.email);

    await page.goto("/account/settings");
    await expect(page.getByRole("heading", { name: "Delete your account" })).toBeVisible();
    // The coins notice is part of the contract: deleting never refunds or transfers a balance.
    await expect(
      page.getByText(/coins left on the account stay with it/i).first(),
    ).toBeVisible();

    await page.getByRole("button", { name: "Delete my account" }).click();
    const submit = page.getByRole("button", { name: "Delete this account" });
    await expect(submit).toBeDisabled();

    await page.getByLabel("Current password").fill(PASSWORD);
    await expect(submit).toBeDisabled();

    // A near miss must not arm the button either.
    await page.getByLabel("Type delete to confirm").fill("Delete now");
    await expect(submit).toBeDisabled();

    await page.getByLabel("Type delete to confirm").fill("delete");
    await expect(submit).toBeEnabled();

    // Closing without submitting must close the dialog and leave the session alone.
    await page.getByRole("button", { name: "Cancel" }).click();
    await expect(page.getByRole("dialog")).toBeHidden();
    await expect(
      page.getByRole("heading", { name: "Account settings", exact: true }),
    ).toBeVisible();
  });
});
