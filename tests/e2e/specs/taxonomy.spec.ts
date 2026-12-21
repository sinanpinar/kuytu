import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  expect,
  loginViaApi,
  registerViaApi,
  signIn,
  test,
  unique,
} from "../support";

/**
 * Admin taxonomy (ADR-037).
 *
 * The taxonomy was seeded by migration and only editable through SQL. Two things only a browser can
 * prove: the controls exist on the page, and a category a published story still carries cannot be
 * switched off (the backend answers 409 `CATEGORY_IN_USE`, which would otherwise be a surprise).
 */
test.describe("admin taxonomy", () => {
  test("an admin creates, deactivates and reactivates a category", async ({ page, api }) => {
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    await page.goto("/admin/taxonomy");
    await expect(page.getByRole("heading", { name: "Taxonomy" })).toBeVisible();

    const name = unique("e2e_taxonomy");
    const slug = name.replace(/_/g, "-").toLowerCase();

    await page.getByLabel("Name").first().fill(name);
    await page.getByRole("button", { name: "Add category" }).click();
    await expect(page.getByText("The record was created.")).toBeVisible();

    // The row is listed, active, and starts with no published stories.
    const row = page.locator("tr", { hasText: slug });
    await expect(row).toBeVisible();
    await expect(row.getByText("Active", { exact: true })).toBeVisible();

    await row.getByRole("button", { name: "Deactivate" }).click();
    await expect(page.getByText(/switched off and hidden/i)).toBeVisible();
    await page.reload();
    const offRow = page.locator("tr", { hasText: slug });
    await expect(offRow.getByText("Inactive", { exact: true })).toBeVisible();

    // It stays listed while inactive — that is the whole point of the admin view.
    await offRow.getByRole("button", { name: "Activate" }).click();
    await expect(page.getByText("The record is active again.")).toBeVisible();
    await page.reload();
    // `.first()` after a reload: the streamed shell renders the table twice.
    await expect(
      page.locator("tr", { hasText: slug }).getByText("Active", { exact: true }).first(),
    ).toBeVisible();
  });

  test("a category a published story uses cannot be deactivated", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const author = await registerViaApi(api, "e2e_tax_author");
    const adminHeaders = { Authorization: `Bearer ${admin.access_token}` };

    const slug = unique("e2e-tax-used").replace(/_/g, "-").toLowerCase();
    const created = await api.post("/api/v1/categories", {
      headers: adminHeaders,
      data: { name: `E2E Used ${slug}`, slug },
    });
    expect(created.status()).toBe(201);
    const categoryId = (await created.json()).id as number;

    // Publish one story that carries it, so the category page is live.
    const authorHeaders = { Authorization: `Bearer ${author.token}` };
    const title = unique("e2e_tax_story");
    const story = await (
      await api.post("/api/v1/stories", {
        headers: authorHeaders,
        data: { title, category_ids: [categoryId] },
      })
    ).json();
    await api.post(`/api/v1/stories/${story.id}/chapters`, {
      headers: authorHeaders,
      data: { title: `${title} — chapter 1`, content: "A chapter that will be published." },
    });
    await api.post(`/api/v1/stories/${story.id}/submit`, { headers: authorHeaders });
    await api.post(`/api/v1/moderation/queue/${story.id}/approve`, { headers: adminHeaders });

    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    await page.goto("/admin/taxonomy");

    const row = page.locator("tr", { hasText: slug });
    await expect(row).toBeVisible();
    // The usage count explains the refusal before it happens.
    await expect(row.getByText(/^\d+$/).last()).not.toHaveText("0");

    await row.getByRole("button", { name: "Deactivate" }).click();
    await expect(page.getByText(/published stories still use this category/i)).toBeVisible();
    await expect(row.getByText("Active", { exact: true })).toBeVisible();
  });

  test("an admin clears a used category from its stories and can then switch it off", async ({
    page,
    api,
  }) => {
    // ADR-040: the way out of the 409. Before this, an admin had to open every story by hand.
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const author = await registerViaApi(api, "e2e_tax_detach");
    const adminHeaders = { Authorization: `Bearer ${admin.access_token}` };

    const slug = unique("e2e-tax-detach").replace(/_/g, "-").toLowerCase();
    const created = await api.post("/api/v1/categories", {
      headers: adminHeaders,
      data: { name: `E2E Detach ${slug}`, slug },
    });
    expect(created.status()).toBe(201);
    const categoryId = (await created.json()).id as number;

    // One published story and one draft both carry it: the draft matters, because approving it
    // would publish a dead `/category/<slug>` link.
    const authorHeaders = { Authorization: `Bearer ${author.token}` };
    const title = unique("e2e_tax_detach_story");
    const story = await (
      await api.post("/api/v1/stories", {
        headers: authorHeaders,
        data: { title, category_ids: [categoryId] },
      })
    ).json();
    await api.post(`/api/v1/stories/${story.id}/chapters`, {
      headers: authorHeaders,
      data: { title: `${title} — chapter 1`, content: "A chapter that will be published." },
    });
    await api.post(`/api/v1/stories/${story.id}/submit`, { headers: authorHeaders });
    await api.post(`/api/v1/moderation/queue/${story.id}/approve`, { headers: adminHeaders });
    await api.post("/api/v1/stories", {
      headers: authorHeaders,
      data: { title: unique("e2e_tax_detach_draft"), category_ids: [categoryId] },
    });

    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    await page.goto("/admin/taxonomy");

    const row = page.locator("tr", { hasText: slug });
    await expect(row).toBeVisible();

    // The 409 comes first — the guard still owns the decision.
    await row.getByRole("button", { name: "Deactivate" }).click();
    await expect(page.getByText(/published stories still use this category/i)).toBeVisible();

    // Then the bulk detach, confirmed through the dialog.
    await row.getByRole("button", { name: "Remove from stories" }).click();
    await expect(
      page.getByRole("heading", { name: "Remove this record from every story" }),
    ).toBeVisible();
    await page.getByRole("button", { name: "Remove from stories" }).last().click();
    await expect(page.getByText("Removed from the stories.")).toBeVisible();

    // The detach did not deactivate anything: switching off stays a second, explicit click.
    // (`.first()` everywhere after a reload: the streamed shell renders the table twice.)
    await page.reload();
    const freedRow = page.locator("tr", { hasText: slug }).first();
    await expect(freedRow.getByText("Active", { exact: true }).first()).toBeVisible();
    await expect(freedRow.getByRole("button", { name: "Remove from stories" })).toHaveCount(0);

    // Now the same button that was refused succeeds.
    await freedRow.getByRole("button", { name: "Deactivate" }).first().click();
    await expect(page.getByText(/switched off and hidden/i).first()).toBeVisible();

    // The story lost the category, and its page still renders.
    const after = await api.get(`/api/v1/stories/${story.id}`);
    expect(after.status()).toBe(200);
    expect((await after.json()).categories).toEqual([]);
  });

  test("a reader cannot open the taxonomy page", async ({ page, api }) => {
    const reader = await registerViaApi(api, "e2e_tax_reader");
    await signIn(page, reader.email);

    const response = await page.goto("/admin/taxonomy");
    expect(response?.status()).toBe(404);
  });
});
