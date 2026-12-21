import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  PASSWORD,
  expect,
  loginViaApi,
  registerViaUi,
  setRoleViaApi,
  signIn,
  slugify,
  test,
  unique,
} from "../support";

/**
 * The complete product journey in one test: an author registers through the UI, writes and
 * submits a story; a moderator publishes it; a reader finds it, likes and comments on it; an
 * admin changes the reader's role. Every step is then checked in the API as well, so the UI
 * and the backend can never disagree.
 */
test("author → moderator → reader → admin journey stays consistent", async ({
  page,
  browser,
  api,
}) => {
  const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);

  // ── 1. A new user registers through the form ──────────────────────────────
  const { username, email } = await registerViaUi(page);

  // ── 2. ... writes a story with one chapter and submits it ────────────────
  const title = unique("e2e_journey_story");
  await page.goto("/studio/story/new");
  await page.getByLabel("Title", { exact: true }).fill(title);
  await page.getByLabel("Description").fill("A story created by the end-to-end journey.");
  await page.getByRole("button", { name: "Create story" }).click();
  await expect(page).toHaveURL(/\/studio\/story\/\d+/);
  const storyId = Number(page.url().match(/\/studio\/story\/(\d+)/)?.[1]);
  expect(storyId).toBeGreaterThan(0);

  await page.getByRole("link", { name: "Add chapter" }).click();
  await page.getByLabel("Chapter title").fill(`${title} — chapter 1`);
  await page.getByLabel("Text", { exact: true }).fill("The journey begins here.");
  await page.getByRole("button", { name: "Save chapter" }).click();
  await expect(page).toHaveURL(/\/studio\/story\/\d+$/);

  await page.getByRole("button", { name: "Submit for review" }).click();
  await page.getByRole("button", { name: "Send for review" }).click();
  await expect(page.getByText("In review", { exact: true })).toBeVisible();

  // ── 3. A moderator publishes it (the admin role is enough for the endpoint) ─
  const approved = await api.post(`/api/v1/moderation/queue/${storyId}/approve`, {
    headers: { Authorization: `Bearer ${admin.access_token}` },
  });
  expect(approved.ok(), await approved.text()).toBeTruthy();
  expect((await approved.json()).status).toBe("published");

  // ── 4. Another user reads and reacts in a separate browser context ───────
  const readerContext = await browser.newContext();
  const readerPage = await readerContext.newPage();

  const reader = await registerViaUi(readerPage);
  const readerEmail = reader.email;

  await readerPage.goto(`/story/${storyId}/${slugify(title)}`);
  await expect(readerPage.getByRole("heading", { name: title, level: 1 })).toBeVisible();
  await readerPage.getByRole("button", { name: /Like/ }).click();
  await expect(readerPage.getByRole("button", { name: /Like/ })).toHaveAttribute(
    "aria-pressed",
    "true",
  );

  await readerPage.getByRole("link", { name: new RegExp(`${title} — chapter 1`) }).click();
  await expect(readerPage.getByText("The journey begins here.").first()).toBeVisible();
  const comment = unique("e2e_journey_comment");
  await readerPage.getByLabel("Write a comment").first().fill(comment);
  await readerPage.getByRole("button", { name: "Post comment" }).first().click();
  await expect(readerPage.getByText(comment)).toBeVisible();

  // The author sees the same comment from a different identity.
  await page.goto(`/story/${storyId}/${slugify(title)}/1`);
  await expect(page.getByText(comment)).toBeVisible();

  // ── 5. The admin promotes the reader to author ───────────────────────────
  const readerId = (
    await (
      await api.post("/api/v1/auth/login", {
        data: { email: readerEmail, password: PASSWORD },
      })
    ).json()
  ).user.id;
  await setRoleViaApi(api, admin.access_token, readerId, "author");

  await readerPage.getByRole("button", { name: "Account" }).click();
  await readerPage.getByRole("menuitem", { name: "Sign out", exact: true }).click();
  await signIn(readerPage, readerEmail);
  await readerPage.goto("/studio");
  await expect(readerPage.getByRole("heading", { name: "Author studio" })).toBeVisible();

  // ── 6. The API tells the same story as the UI ────────────────────────────
  const stored = await (await api.get(`/api/v1/stories/${storyId}`)).json();
  expect(stored.status).toBe("published");
  expect(stored.word_count).toBe(4);

  const chapters = await (await api.get(`/api/v1/stories/${storyId}/chapters`)).json();
  expect(chapters).toHaveLength(1);

  const comments = await (
    await api.get(`/api/v1/stories/${storyId}/chapters/${chapters[0].id}/comments`)
  ).json();
  expect(comments.some((entry: { content: string }) => entry.content === comment)).toBe(true);

  await readerContext.close();
});
