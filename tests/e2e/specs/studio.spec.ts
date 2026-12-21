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

test.describe("author studio", () => {
  test("an author can create a story, add a chapter and submit it for review", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_studio");
    await signIn(page, account.email);

    const title = unique("e2e_ui_story");

    await page.goto("/studio");
    await page.waitForLoadState("networkidle");
    await expect(
      page.getByRole("heading", { name: "Your stories" }),
    ).toBeVisible();
    await expect(page.getByText("No stories yet")).toBeVisible();

    await page.getByRole("link", { name: "New story" }).click();
    await page.getByLabel("Title", { exact: true }).fill(title);
    await page.getByLabel("Description").fill("Created from the browser test.");
    await page.getByRole("button", { name: "Create story" }).click();

    await expect(page).toHaveURL(/\/studio\/story\/\d+/);
    await expect(page.getByRole("heading", { name: title })).toBeVisible();
    await expect(page.getByText("Draft", { exact: true })).toBeVisible();

    // The story list is server-rendered from the API, so the new draft is listed immediately.
    await page.goto("/studio");
    // Two lists can show the same story (the API list and the browser-local history).
    const storyLink = page
      .getByRole("link", { name: new RegExp(title) })
      .first();
    await expect(storyLink).toBeVisible();
    await storyLink.click();

    await page.getByRole("link", { name: "Add chapter" }).click();
    await page.getByLabel("Chapter title").fill(`${title} — chapter 1`);
    await page
      .getByLabel("Text", { exact: true })
      .fill("First paragraph of the end-to-end story.");
    await page.getByRole("button", { name: "Save chapter" }).click();

    await expect(page).toHaveURL(/\/studio\/story\/\d+$/);
    await expect(page.getByText(`${title} — chapter 1`)).toBeVisible();

    await page.getByRole("button", { name: "Submit for review" }).click();
    await page.getByRole("button", { name: "Send for review" }).click();

    await expect(page.getByText("In review", { exact: true })).toBeVisible();
    // Submitting locks the details: the title input becomes read-only.
    await expect(page.getByLabel("Title", { exact: true })).toBeDisabled();
  });

  test("the author can edit the details of a draft and delete a chapter", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_studio_edit");
    await signIn(page, account.email);

    const title = unique("e2e_ui_edit");
    await page.goto("/studio/story/new");
    await page.getByLabel("Title", { exact: true }).fill(title);
    await page.getByRole("button", { name: "Create story" }).click();
    await expect(page).toHaveURL(/\/studio\/story\/\d+/);

    const renamed = `${title} renamed`;
    await page.getByLabel("Title", { exact: true }).fill(renamed);
    await page.getByRole("button", { name: "Save details" }).click();
    await expect(
      page.getByText("Saved", { exact: true }).first(),
    ).toBeVisible();
    await page.reload();
    await expect(page.getByLabel("Title", { exact: true })).toHaveValue(
      renamed,
    );

    await page.getByRole("link", { name: "Add chapter" }).click();
    await page.getByLabel("Chapter title").fill(`${renamed} — chapter 1`);
    await page
      .getByLabel("Text", { exact: true })
      .fill("A chapter that is about to be deleted.");
    await page.getByRole("button", { name: "Save chapter" }).click();
    await expect(page).toHaveURL(/\/studio\/story\/\d+$/);

    // Every chapter row links to its editor; the accessible name is the chapter title.
    await page
      .getByRole("link", { name: new RegExp(`${renamed} — chapter 1`) })
      .click();
    await page.getByRole("button", { name: "Delete chapter" }).first().click();
    await page.getByRole("button", { name: "Delete chapter" }).last().click();

    await expect(page).toHaveURL(/\/studio\/story\/\d+$/);
    await expect(page.getByText("No chapters yet.")).toBeVisible();
  });

  test('a second "Add chapter" opens an empty form with an enabled save button', async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_studio_second");
    await signIn(page, account.email);

    const title = unique("e2e_ui_second");
    await page.goto("/studio/story/new");
    await page.getByLabel("Title", { exact: true }).fill(title);
    await page.getByRole("button", { name: "Create story" }).click();
    await expect(page).toHaveURL(/\/studio\/story\/\d+/);

    // First chapter leaves its values behind in the form the client keeps for this route.
    await page.getByRole("link", { name: "Add chapter" }).click();
    await page.getByLabel("Chapter title").fill(`${title} — first`);
    await page
      .getByLabel("Text", { exact: true })
      .fill("Body of the first chapter.");
    await page.getByRole("button", { name: "Save chapter" }).click();
    await expect(page).toHaveURL(/\/studio\/story\/\d+$/);
    await expect(page.getByText(`${title} — first`)).toBeVisible();

    // The same route is restored from the client cache: it must still open a clean form and
    // must not keep the "Saving…" state of the finished request.
    await page.getByRole("link", { name: "Add chapter" }).click();
    await expect(
      page.getByRole("heading", { name: "New chapter" }),
    ).toBeVisible();
    await expect(page.getByLabel("Chapter title")).toHaveValue("");
    await expect(page.getByLabel("Text", { exact: true })).toHaveValue("");
    await expect(
      page.getByRole("button", { name: "Save chapter" }),
    ).toBeEnabled();

    // The empty form is usable: the second chapter can be created from it.
    await page.getByLabel("Chapter title").fill(`${title} — second`);
    await page
      .getByLabel("Text", { exact: true })
      .fill("Body of the second chapter.");
    await page.getByRole("button", { name: "Save chapter" }).click();
    await expect(page).toHaveURL(/\/studio\/story\/\d+$/);
    await expect(page.getByText(`${title} — second`)).toBeVisible();

    // "New story" is restored the same way: it must not keep an abandoned draft title.
    // Hidden routes stay in the DOM, so the field is addressed by its id.
    const newStoryTitle = page.locator("#story-title:visible");
    await page.getByRole("link", { name: "Author studio" }).first().click();
    await page.getByRole("link", { name: "New story" }).first().click();
    await newStoryTitle.fill("abandoned draft title");
    await page.getByRole("link", { name: "Author studio" }).first().click();
    await page.getByRole("link", { name: "New story" }).first().click();
    await expect(newStoryTitle).toHaveValue("");
  });

  test("the author can withdraw a pending story back to draft", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_studio_withdraw");
    await signIn(page, account.email);
    const headers = { Authorization: `Bearer ${account.token}` };
    const story = await (
      await api.post("/api/v1/stories", {
        headers,
        data: { title: unique("e2e_withdraw"), description: "Withdraw me." },
      })
    ).json();
    await api.post(`/api/v1/stories/${story.id}/chapters`, {
      headers,
      data: {
        title: "Chapter 1",
        content: "A complete chapter for the review.",
      },
    });
    expect(
      (await api.post(`/api/v1/stories/${story.id}/submit`, { headers })).ok(),
    ).toBeTruthy();

    await page.goto(`/studio/story/${story.id}`);
    await page.waitForLoadState("networkidle");
    await expect(
      page.getByText("In review", { exact: true }).first(),
    ).toBeVisible();
    await page.getByRole("button", { name: "Withdraw" }).click();
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Withdraw" })
      .click();
    await expect(page.getByText("Draft", { exact: true })).toBeVisible();
    await expect(page.getByLabel("Title", { exact: true })).toBeEnabled();
  });

  test("an author can edit and republish an unpublished story", async ({
    page,
    api,
  }) => {
    const author = await registerViaApi(api, "e2e_studio_republish");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const title = unique("e2e_republish");
    const { story } = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      title,
    );

    await signIn(page, author.email);
    await page.goto(`/studio/story/${story.id}`);
    await expect(
      page.getByText("Published", { exact: true }).first(),
    ).toBeVisible();

    await page.getByRole("button", { name: "Unpublish story" }).click();
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Unpublish" })
      .click();

    // Hidden stories stay editable and offer a republish action instead of only delete.
    await expect(
      page.getByText("Unpublished", { exact: true }).first(),
    ).toBeVisible();
    await expect(page.getByText("Not public right now")).toBeVisible();
    await expect(page.getByLabel("Title", { exact: true })).toBeEnabled();

    const revised = `${title} revised`;
    await page.getByLabel("Title", { exact: true }).fill(revised);
    await page.getByRole("button", { name: "Save details" }).click();
    await expect(
      page.getByText("Saved", { exact: true }).first(),
    ).toBeVisible();

    await page.getByRole("button", { name: "Publish again" }).click();
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Publish again" })
      .click();
    await expect(
      page.getByText("In review", { exact: true }).first(),
    ).toBeVisible();
  });

  test("the details form shows and saves the story's tags", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_studio_tags");
    await signIn(page, account.email);
    const headers = { Authorization: `Bearer ${account.token}` };

    const tags = await (await api.get("/api/v1/tags")).json();
    const [first, second] = tags as Array<{ id: number; name: string }>;

    const created = await api.post("/api/v1/stories", {
      headers,
      data: { title: unique("e2e_ui_tags"), tag_ids: [first.id] },
    });
    const story = await created.json();

    // StoryResponse returns the attached tags, so the edit form must open with them checked
    // instead of hiding the tag block.
    await page.goto(`/studio/story/${story.id}`);
    await expect(
      page.getByRole("checkbox", { name: first.name, exact: true }),
    ).toBeChecked();
    await expect(
      page.getByRole("checkbox", { name: second.name, exact: true }),
    ).not.toBeChecked();

    // Adding a tag and saving must persist it.
    await page
      .getByRole("checkbox", { name: second.name, exact: true })
      .check();
    await page.getByRole("button", { name: "Save details" }).click();
    await expect(
      page.getByText("Saved", { exact: true }).first(),
    ).toBeVisible();
    await page.reload();
    await expect(
      page.getByRole("checkbox", { name: first.name, exact: true }),
    ).toBeChecked();
    await expect(
      page.getByRole("checkbox", { name: second.name, exact: true }),
    ).toBeChecked();

    // Removing a tag must persist too: the form always sends the full selection.
    await page
      .getByRole("checkbox", { name: first.name, exact: true })
      .uncheck();
    await page.getByRole("button", { name: "Save details" }).click();
    await expect(
      page.getByText("Saved", { exact: true }).first(),
    ).toBeVisible();
    await page.reload();
    await expect(
      page.getByRole("checkbox", { name: first.name, exact: true }),
    ).not.toBeChecked();
    await expect(
      page.getByRole("checkbox", { name: second.name, exact: true }),
    ).toBeChecked();
  });

  test("a record retired while the draft carried it does not block saving", async ({ page, api }) => {
    // B-85: the picker lists only active records (the public catalogue endpoints hide the rest), but
    // `StoryResponse` still reports the retired one. Sending it back made the save fail with
    // "Inactive category cannot be assigned" — and the checkbox was not rendered, so the author had
    // no way to remove it. The form now drops what it cannot show.
    const author = await registerViaApi(api, "e2e_studio_retired");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const adminHeaders = { Authorization: `Bearer ${admin.access_token}` };

    const slug = unique("e2e-retired").replace(/_/g, "-").toLowerCase();
    const category = await (
      await api.post("/api/v1/categories", {
        headers: adminHeaders,
        data: { name: `E2E Retired ${slug}`, slug },
      })
    ).json();

    const title = unique("e2e_ui_retired");
    const story = await (
      await api.post("/api/v1/stories", {
        headers: { Authorization: `Bearer ${author.token}` },
        data: { title, category_ids: [category.id] },
      })
    ).json();

    // A draft is invisible to `is_used` (it counts published stories only), so this succeeds.
    const off = await api.patch(`/api/v1/categories/${category.id}`, {
      headers: adminHeaders,
      data: { is_active: false },
    });
    expect(off.status()).toBe(200);

    await signIn(page, author.email);
    await page.goto(`/studio/story/${story.id}`);

    // The retired category is not offered, so it cannot be checked either.
    await expect(page.getByRole("checkbox", { name: `E2E Retired ${slug}` })).toHaveCount(0);

    const renamed = `${title} renamed`;
    await page.locator("#story-title:visible").fill(renamed);
    await page.getByRole("button", { name: "Save details" }).click();

    // Saving succeeds instead of answering 422, and the retired assignment is gone.
    await expect(page.getByText("Saved", { exact: true }).first()).toBeVisible();
    const after = await api.get(`/api/v1/stories/${story.id}`, {
      headers: { Authorization: `Bearer ${author.token}` },
    });
    const body = await after.json();
    expect(body.title).toBe(renamed);
    expect(body.categories).toEqual([]);
  });

  test("another author cannot open someone else's studio page", async ({
    page,
    api,
  }) => {
    const owner = await registerViaApi(api, "e2e_owner");
    const intruder = await registerViaApi(api, "e2e_intruder");

    const created = await api.post("/api/v1/stories", {
      headers: { Authorization: `Bearer ${owner.token}` },
      data: { title: unique("e2e_private") },
    });
    const story = await created.json();

    await signIn(page, intruder.email);
    await page.goto(`/studio/story/${story.id}`);
    // The API answers 404 for a foreign draft, so the page renders the not-found view.
    await expect(
      page.getByRole("heading", { name: "This page does not exist" }),
    ).toBeVisible();
    await expect(page.getByText("e2e_private")).toHaveCount(0);
  });
});
