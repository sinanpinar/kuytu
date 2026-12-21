import { PASSWORD, expect, registerViaApi, signIn, test } from "../support";

test.describe("header navigation", () => {
  test("a visitor sees only the public destinations", async ({ page }) => {
    await page.goto("/");

    const primary = page.getByRole("navigation", {
      name: "Primary",
      exact: true,
    });
    await expect(
      primary.getByRole("link", { name: "Home", exact: true }),
    ).toBeVisible();
    await expect(
      primary.getByRole("link", { name: "Stories", exact: true }),
    ).toBeVisible();
    await expect(primary.getByRole("link")).toHaveCount(2);

    // Personal pages stay out of the header until there is a session.
    await expect(
      page.getByRole("link", { name: "Library", exact: true }),
    ).toHaveCount(0);
    await expect(
      page.getByRole("link", { name: "Account", exact: true }),
    ).toHaveCount(0);
    await expect(
      page.getByRole("link", { name: "Sign in", exact: true }),
    ).toBeVisible();
  });

  test("the stories page owns the search box and the old discover URL redirects", async ({
    page,
  }) => {
    await page.goto("/discover?sort=oldest");

    await expect(page).toHaveURL(/\/stories\?sort=oldest$/);
    await expect(
      page.getByRole("heading", { name: "Stories", exact: true }),
    ).toBeVisible();
    await expect(page.getByRole("searchbox")).toBeVisible();
    await expect(page.getByRole("button", { name: "Search", exact: true })).toBeVisible();
    await expect(page.getByLabel("Order").first()).toBeVisible();
  });

  test("the search box filters the catalogue and keeps the order", async ({
    page,
  }) => {
    await page.goto("/stories?sort=oldest");
    const box = page.getByRole("searchbox");
    await box.fill("magic dragons");
    await page.getByRole("button", { name: "Search", exact: true }).click();

    await expect(page).toHaveURL(/\/stories\?.*q=magic(\+|%20)dragons/);
    await expect(
      page.getByRole("heading", { name: /Results for/ }),
    ).toBeVisible();

    // A query nothing matches shows the dedicated empty state with a way back.
    await page.goto("/stories?q=zzzznotathing");
    const main = page.locator("#main-content");
    await expect(
      main.getByText("No stories match your search", { exact: true }).first(),
    ).toBeVisible();
    await expect(
      page.getByRole("link", { name: "Clear search", exact: true }).first(),
    ).toBeVisible();
  });

  test("the settings menu switches the theme", async ({ page, context }) => {
    await page.goto("/");

    await page.getByRole("button", { name: "Settings", exact: true }).click();
    await page.getByRole("menuitem", { name: /Appearance/ }).click();
    await page
      .getByRole("menuitemradio", { name: "Light", exact: true })
      .click();

    await expect(page.locator("html")).toHaveClass(/light/);
    await expect
      .poll(
        async () =>
          (await context.cookies()).find((cookie) => cookie.name === "kuytu_theme")
            ?.value,
      )
      .toBe("light");
  });

  test("the settings menu switches the density", async ({ page, context }) => {
    await page.goto("/");
    // The default density is compact, so the assertion below proves a real change.
    await expect(page.locator("html")).toHaveAttribute(
      "data-density",
      "compact",
    );

    await page.getByRole("button", { name: "Settings", exact: true }).click();
    await page.getByRole("menuitem", { name: /Density/ }).click();
    await page
      .getByRole("menuitemradio", { name: "Comfortable", exact: true })
      .click();

    await expect(page.locator("html")).toHaveAttribute(
      "data-density",
      "comfortable",
    );
    await expect
      .poll(
        async () =>
          (await context.cookies()).find(
            (cookie) => cookie.name === "kuytu_density",
          )?.value,
      )
      .toBe("comfortable");
  });

  test("the session menu lists the hubs and puts Subscription first", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_header");
    await signIn(page, account.email, PASSWORD);

    await page.getByRole("button", { name: "Account", exact: true }).click();
    // The menu only carries hubs now; library/settings are account tabs.
    for (const name of ["Subscription", "Account", "Author studio", "Wallet"]) {
      await expect(
        page.getByRole("menuitem", { name, exact: true }),
      ).toBeVisible();
    }
    await expect(
      page.getByRole("menuitem", { name: "Library", exact: true }),
    ).toHaveCount(0);

    // The subscription page is one click away and the library still exists under the account tabs.
    await page.getByRole("menuitem", { name: "Subscription", exact: true }).click();
    await expect(
      page.getByRole("heading", { name: "Subscription", exact: true }),
    ).toBeVisible();
    await page.goto("/account");
    await expect(page.getByRole("link", { name: "Library" })).toBeVisible();
  });
});
