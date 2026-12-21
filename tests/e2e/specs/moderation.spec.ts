import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  expect,
  loginViaApi,
  publishStoryViaApi,
  registerViaApi,
  setRoleViaApi,
  signIn,
  slugify,
  test,
  unique,
} from "../support";

test.describe("moderation", () => {
  test("a moderator reviews and approves a story through the queue", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const author = await registerViaApi(api, "e2e_mod_author");
    const moderator = await registerViaApi(api, "e2e_mod_ui");
    await setRoleViaApi(api, admin.access_token, moderator.id, "moderator");

    const title = unique("e2e_queue_story");
    const headers = { Authorization: `Bearer ${author.token}` };
    const story = await (
      await api.post("/api/v1/stories", { headers, data: { title } })
    ).json();
    await api.post(`/api/v1/stories/${story.id}/chapters`, {
      headers,
      data: { title: `${title} — chapter 1`, content: "A chapter waiting for review." },
    });
    await api.post(`/api/v1/stories/${story.id}/submit`, { headers });

    // The story is not public while it waits for a decision: the page renders not-found.
    await page.goto(`/story/${story.id}/${slugify(title)}`);
    await expect(page.getByRole("heading", { name: "This page does not exist" })).toBeVisible();

    await page.context().clearCookies();
    await signIn(page, moderator.email);

    await page.goto("/moderation?sort=newest");
    await page.waitForLoadState("networkidle");
    await expect(page.getByRole("heading", { name: "Review queue" })).toBeVisible();
    await expect(page.getByRole("link", { name: title })).toBeVisible();

    // The row links the author to the user record (ADR-141).
    const row = page.locator("li").filter({ has: page.getByRole("link", { name: title }) });
    await expect(row.getByRole("link", { name: `#${author.id}` })).toBeVisible();

    // The trigger opens a confirmation dialog whose action performs the change. Scope both
    // clicks to this story's row: the queue may hold other submissions.
    await row.getByRole("button", { name: "Approve" }).click();
    await page.getByRole("button", { name: "Approve" }).last().click();
    await expect(page.getByText("The story is published.")).toBeVisible();

    // The decided case remains in the audit "All" view but leaves the actionable tab.
    await page.goto("/moderation?sort=newest&ai_status=needs_human");
    await expect(page.getByRole("link", { name: title })).toHaveCount(0);

    const published = await page.goto(`/story/${story.id}/${slugify(title)}`);
    expect(published?.status()).toBe(200);
    await expect(page.getByRole("heading", { name: title, level: 1 })).toBeVisible();
  });

  test("a report row opens its case page and a banned term asks before deleting", async ({
    page,
    api,
  }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const author = await registerViaApi(api, "e2e_mod_rep_author");
    const moderator = await registerViaApi(api, "e2e_mod_rep");
    await setRoleViaApi(api, admin.access_token, moderator.id, "moderator");

    const published = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      unique("e2e_mod_rep_story"),
    );
    const created = await api.post("/api/v1/reports/content", {
      headers: { Authorization: `Bearer ${author.token}` },
      data: {
        target_type: "story",
        target_id: published.story.id,
        policy_clause: "3.1",
        reason: "An e2e report filed through the moderation spec.",
      },
    });
    expect(created.status(), await created.text()).toBe(201);
    const reportId = ((await created.json()) as { id: number }).id;

    const term = unique("e2e_mod_term");
    const added = await api.post("/api/v1/admin/banned-terms", {
      headers: { Authorization: `Bearer ${moderator.token}` },
      data: { term, is_regex: false },
    });
    expect(added.status(), await added.text()).toBe(201);

    await signIn(page, moderator.email);

    // A report row links to its own case page — it used to open the inbox list (ADR-141).
    await page.goto("/moderation?target_type=report&ai_status=all&sort=newest");
    await page.waitForLoadState("networkidle");
    const caseLink = page.getByRole("link", { name: `Content report #${reportId}` });
    await expect(caseLink).toBeVisible();
    await expect(caseLink).toHaveAttribute("href", `/moderation/reports/content/${reportId}`);
    await caseLink.click();
    await expect(
      page.getByRole("heading", { name: `Content report #${reportId}` }),
    ).toBeVisible();
    await expect(page.getByText("Report details")).toBeVisible();
    await expect(page.getByText("3.1")).toBeVisible();

    // Deleting a banned term goes through the confirmation dialog.
    await page.goto("/moderation/banned-terms");
    const termRow = page.locator("li").filter({ hasText: term });
    await termRow.getByRole("button", { name: "Delete" }).click();
    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toBeVisible();
    await expect(dialog.getByText("Delete this banned term?")).toBeVisible();
    await dialog.getByRole("button", { name: "Delete term" }).click();
    await expect(page.getByText(term)).toHaveCount(0);
  });

  test("a regular user cannot open the moderation area", async ({ page, api }) => {
    const reader = await registerViaApi(api, "e2e_mod_denied");
    await signIn(page, reader.email);

    const response = await page.goto("/moderation?sort=newest");
    expect(response?.status()).toBe(404);
    await expect(page.getByRole("heading", { name: "This page does not exist" })).toBeVisible();
  });
});
