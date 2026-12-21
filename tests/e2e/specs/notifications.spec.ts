import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  expect,
  loginViaApi,
  publishStoryViaApi,
  registerViaApi,
  signIn,
  test,
  unique,
} from "../support";

test.describe("notifications", () => {
  test("the header bell links to the page and the badge clears when everything is read", async ({
    page,
    api,
  }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const author = await registerViaApi(api, "e2e_notif_ui");

    // Approving the story writes one `story_approved` notification for the author.
    await publishStoryViaApi(api, author.token, admin.access_token, unique("e2e_notif_story"));

    await signIn(page, author.email);
    await page.goto("/");

    const bell = page.getByRole("button", { name: /^Notifications/ });
    await expect(bell).toBeVisible();
    await expect(bell).toHaveAccessibleName(/1 unread notifications/);

    // The panel lists the newest notification and is the only route to the full page.
    await bell.click();
    await expect(page.getByRole("heading", { name: "Notifications" })).toBeVisible();
    await expect(page.getByText("Story approved")).toBeVisible();
    await expect(page.getByText("Mark all as read").first()).toBeVisible();

    await page.getByRole("link", { name: "See all notifications" }).click();
    await page.waitForURL("**/account/notifications");
    await expect(page.getByRole("heading", { name: "Notifications", level: 1 })).toBeVisible();
    await expect(page.getByText("1 unread")).toBeVisible();

    // Reading everything clears both the page counter and the header badge.
    await page.getByRole("button", { name: "Mark all as read" }).click();
    await expect(page.getByRole("button", { name: /^Notifications$/ })).toBeVisible();
    await expect(page.getByText("1 unread")).toBeHidden();

    // The unread filter is applied by the API, so the empty state is a real server response.
    // Asserted through `main`: Next keeps the previous shell hidden while the new route streams,
    // so a bare text locator can match the not-yet-revealed copy.
    await page.goto("/account/notifications?filter=unread");
    await page.waitForLoadState("networkidle");
    await expect(page.locator("main")).toContainText("No unread notifications");
    await page.getByRole("link", { name: "Show all" }).click();
    await page.waitForURL("**/account/notifications");
    await expect(page.locator("main")).toContainText("Story approved");
  });

  test("a notification row opens the story it is about", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const author = await registerViaApi(api, "e2e_notif_link");
    const title = unique("e2e_notif_link_story");
    await publishStoryViaApi(api, author.token, admin.access_token, title);

    await signIn(page, author.email);
    await page.goto("/account/notifications");

    await page.getByRole("link", { name: /Story approved/ }).click();
    // The deep link is the author's own studio workspace, not the public page.
    await expect(page).toHaveURL(/\/studio\/story\/\d+/);
    await expect(page.getByRole("heading", { name: title })).toBeVisible();
  });

  test("an anonymous visitor sees no bell", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("button", { name: /^Notifications/ })).toHaveCount(0);
  });
});
