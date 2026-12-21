import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  expect,
  loginViaApi,
  publishStoryViaApi,
  registerViaApi,
  signIn,
  slugify,
  test,
  unique,
} from "../support";

test.describe("AI disclosure", () => {
  test("an AI-generated story carries the badge in the list and on its page", async ({
    page,
    api,
  }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const author = await registerViaApi(api, "e2e_ai_badge");
    const headers = { Authorization: `Bearer ${author.token}` };

    // The generation job creates the story already flagged; this reproduces that shape.
    const aiTitle = unique("e2e_ai_badge_story");
    const aiStory = await (
      await api.post("/api/v1/stories", {
        headers,
        data: { title: aiTitle, description: "Written by the generator.", is_ai_generated: true },
      })
    ).json();
    await api.post(`/api/v1/stories/${aiStory.id}/chapters`, {
      headers,
      data: { title: `${aiTitle} — chapter 1`, content: "A generated chapter." },
    });
    await api.post(`/api/v1/stories/${aiStory.id}/submit`, { headers });
    await api.post(`/api/v1/moderation/queue/${aiStory.id}/approve`, {
      headers: { Authorization: `Bearer ${admin.access_token}` },
    });

    // A human story published in the same run must NOT get the badge.
    const humanTitle = unique("e2e_human_badge_story");
    await publishStoryViaApi(api, author.token, admin.access_token, humanTitle);

    // Newest first does not guarantee our story is on page 1, so the search box narrows to it.
    await page.goto(`/stories?q=${encodeURIComponent(aiTitle)}`);
    await page.waitForLoadState("networkidle");

    const aiCard = page.locator("li", { has: page.getByRole("link", { name: aiTitle }) });
    await expect(aiCard).toHaveCount(1);
    await expect(aiCard.getByTitle(/Written with AI/)).toBeVisible();

    const humanCard = page.locator("li", { has: page.getByRole("link", { name: humanTitle }) });
    await page.goto(`/stories?q=${encodeURIComponent(humanTitle)}`);
    await page.waitForLoadState("networkidle");
    await expect(humanCard.getByTitle(/Written with AI/)).toHaveCount(0);

    // The story page repeats the disclosure next to the categories.
    await page.goto(`/story/${aiStory.id}/${slugify(aiTitle)}`);
    await expect(page.getByTitle(/Written with AI/).first()).toBeVisible();
  });
});
