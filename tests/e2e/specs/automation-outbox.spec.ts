import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  expect,
  pageContent,
  signIn,
  test,
} from "../support";

/**
 * The automation console's outbox.
 *
 * The counters used to be `<span>`s that looked clickable and were not, and the page always rendered
 * the last fifty rows whatever an operator asked for. These specs hold the two halves of the fix:
 * a counter is a link that sets a URL filter, and the list obeys it.
 */
test.describe("automation console", () => {
  test("a counter is a filter link, and the URL carries the choice", async ({ page }) => {
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    await page.goto("/admin/automation");

    await expect(page.getByRole("heading", { name: "Outbox health" })).toBeVisible();

    // Every counter is a link, not decoration.
    const failed = pageContent(page).getByRole("link", { name: /^Failed/ });
    await expect(failed).toBeVisible();
    await failed.click();

    await expect(page).toHaveURL(/status=failed/);
    await expect(pageContent(page).getByRole("link", { name: /^Failed/ })).toHaveAttribute(
      "aria-current",
      "true",
    );

    // "Clear filters" is offered only while a filter is applied, and it goes back to the whole list.
    await pageContent(page).getByRole("link", { name: "Clear filters" }).first().click();
    await expect(page).not.toHaveURL(/status=/);
  });

  test("the event-type filter narrows the table", async ({ page }) => {
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    await page.goto("/admin/automation?event_type=story.submitted");

    await expect(page.getByRole("heading", { name: "Outbox health" })).toBeVisible();
    // The page reports its window, which is what the header made possible.
    await expect(
      pageContent(page).getByText(/Showing \d+–\d+ of \d+|Nothing to show/),
    ).toBeVisible();

    const table = page.locator('table[aria-label="Outbox events"]');
    if (await table.isVisible()) {
      const types = await table.locator("tbody tr td:first-child").allInnerTexts();
      expect(types.length).toBeGreaterThan(0);
      for (const type of types) {
        expect(type.trim()).toBe("story.submitted");
      }
    } else {
      await expect(page.getByText("No event matches these filters.")).toBeVisible();
    }
  });

  test("the mode switch asks before it changes anything", async ({ page }) => {
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    await page.goto("/admin/automation");

    const select = page.getByRole("combobox").first();
    const current = (await select.innerText()).trim();
    // Never pick the mode that is already saved: Save is disabled until the selection changes.
    const target = ["Off", "Shadow", "Assist", "Auto"].find((name) => name !== current) ?? "Auto";

    await select.click();
    await page.getByRole("option", { name: target, exact: true }).click();

    await page.getByRole("button", { name: "Save", exact: true }).click();
    await expect(page.getByRole("alertdialog")).toBeVisible();
    await expect(page.getByText("Change the automation mode?")).toBeVisible();

    // Cancel closes the dialog and leaves the stored mode alone.
    await page.getByRole("button", { name: "Cancel" }).click();
    await expect(page.getByRole("alertdialog")).toBeHidden();
  });
});
