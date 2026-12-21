import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  PASSWORD,
  expect,
  loginViaApi,
  registerViaApi,
  setRoleViaApi,
  signIn,
  test,
  unique,
} from "../support";

test.describe("admin area", () => {
  test("the admin menu is only visible to admins", async ({ page, api }) => {
    const reader = await registerViaApi(api, "e2e_noadmin");

    await signIn(page, reader.email);
    await page.getByRole("button", { name: "Account" }).click();
    await expect(page.getByRole("menuitem", { name: "Account", exact: true })).toBeVisible();
    await expect(page.getByRole("menuitem", { name: "Admin", exact: true })).toHaveCount(0);
    await expect(page.getByRole("menuitem", { name: "Moderation", exact: true })).toHaveCount(0);

    await page.keyboard.press("Escape");
    expect((await page.goto("/admin"))?.status()).toBe(404);
  });

  test("an admin sees the audit log and the admin menu", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    expect(admin.user.role).toBe("admin");

    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    await page.getByRole("button", { name: "Account" }).click();
    await page.getByRole("menuitem", { name: "Admin", exact: true }).click();

    await expect(page).toHaveURL(/\/admin/);
    await expect(page.getByRole("heading", { name: "Admin", exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Audit log" })).toBeVisible();
  });

  test("a user promoted while signed in can open the admin area", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const reader = await registerViaApi(api, "e2e_promoted");

    // The browser session is issued while the account is a plain reader; the promotion happens
    // afterwards, so the access token cookie still claims "user" for the next 15 minutes.
    await signIn(page, reader.email);
    await setRoleViaApi(api, admin.access_token, reader.id, "admin");

    const response = await page.goto("/admin");
    expect(response?.status()).toBe(200);
    await expect(page.getByRole("heading", { name: "Audit log" })).toBeVisible();
  });

  test("an admin changes another user's role from the user page", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const target = await registerViaApi(api, "e2e_role_ui");

    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    await page.goto(`/admin/users/${target.id}`);

    await expect(page.getByRole("heading", { name: /e2e_role_ui/ })).toBeVisible();
    await page.getByLabel("Role").click();
    await page.getByRole("option", { name: "author" }).click();
    await page.getByRole("button", { name: "Update role" }).click();

    await expect(
      page.getByText("The role was updated. The user does not need to sign in again."),
    ).toBeVisible();

    // The API agrees with what the UI just did.
    const response = await api.get(`/api/v1/users/${target.id}`);
    expect(response.ok()).toBeTruthy();
    expect((await response.json()).role).toBe("author");

    // ... and the promoted user really is an author after signing in again.
    const fresh = await api.post("/api/v1/auth/login", {
      data: { email: target.email, password: PASSWORD },
    });
    expect((await fresh.json()).user.role).toBe("author");

    await page.getByRole("button", { name: "Account" }).click();
    await expect(page.getByRole("menuitem", { name: "Admin", exact: true })).toBeVisible();
    expect(admin.user.id).toBeGreaterThan(0);
  });

  test("an admin pauses and resumes an ad campaign", async ({ page, api }) => {
    // `PATCH /admin/ad-campaigns/{id}` existed from the start with nothing to reach it, so a
    // campaign could be created and never switched off.
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const auth = { Authorization: `Bearer ${admin.access_token}` };

    const placements = await api.get("/api/v1/admin/ad-placements", { headers: auth });
    expect(placements.ok()).toBeTruthy();
    const placement = (await placements.json()).find(
      (item: { location: string }) => item.location === "header",
    );
    expect(placement).toBeTruthy();

    const title = unique("e2e_pause_campaign");
    const created = await api.post("/api/v1/admin/ad-campaigns", {
      headers: auth,
      data: {
        title,
        placement_id: placement.id,
        target_url: "https://kuytu.dev/promo",
        text_html: "<p>Sponsored reading</p>",
        is_active: true,
      },
    });
    expect(created.status()).toBe(201);
    const campaignId = (await created.json()).id as number;

    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    await page.goto("/admin/ads");
    // Scope to the campaign list (`ul.divide-y`); a bare `li` also matches the placements strip.
    // `.first()` because the streamed shell repeats the markup while it settles.
    const row = page.locator("ul.divide-y > li", { hasText: title }).first();
    await expect(row.getByText("Active", { exact: true }).first()).toBeVisible();

    await row.getByRole("button", { name: "Pause", exact: true }).first().click();
    await page.getByRole("button", { name: "Pause campaign" }).click();

    // The action refreshes the route; reload so the assertion reads the re-rendered row.
    await expect
      .poll(async () => {
        const response = await api.get("/api/v1/admin/ad-campaigns", { headers: auth });
        const item = (await response.json()).find((row: { id: number }) => row.id === campaignId);
        return item.is_active;
      })
      .toBe(false);
    await page.reload();
    await expect(
      page.locator("ul.divide-y > li", { hasText: title }).first().getByText("Paused", {
        exact: true,
      }),
    ).toBeVisible();

    await page
      .locator("ul.divide-y > li", { hasText: title })
      .first()
      .getByRole("button", { name: "Resume", exact: true })
      .first()
      .click();
    await page.getByRole("button", { name: "Resume campaign" }).click();

    await expect
      .poll(async () => {
        const response = await api.get("/api/v1/admin/ad-campaigns", { headers: auth });
        const item = (await response.json()).find((row: { id: number }) => row.id === campaignId);
        return item.is_active;
      })
      .toBe(true);
    await page.reload();
    await expect(
      page.locator("ul.divide-y > li", { hasText: title }).first().getByText("Active", {
        exact: true,
      }),
    ).toBeVisible();
  });
});
