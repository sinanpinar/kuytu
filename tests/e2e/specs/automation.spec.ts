import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  expect,
  loginViaApi,
  registerViaApi,
  setRoleViaApi,
  signIn,
  test,
  unique,
} from "../support";

/**
 * The automation case page: a story with a `needs_human` review is opened from the queue, the
 * moderator reads why the AI could not decide, claims the case, writes a note and approves it.
 *
 * The review is recorded through the API as a human review with `source: "human"` so the test
 * needs no service key; the page and the card are identical for an AI review.
 */
test.describe("automation case review", () => {
  test("needs human → claim, note and approve", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const author = await registerViaApi(api, "e2e_auto_author");
    const moderator = await registerViaApi(api, "e2e_auto_mod");
    await setRoleViaApi(api, admin.access_token, moderator.id, "moderator");
    const mod = await loginViaApi(api, moderator.email);

    const title = unique("e2e_auto_story");
    const headers = { Authorization: `Bearer ${author.token}` };
    const story = await (
      await api.post("/api/v1/stories", { headers, data: { title } })
    ).json();
    await api.post(`/api/v1/stories/${story.id}/chapters`, {
      headers,
      data: {
        title: `${title} — chapter 1`,
        content: "The character arrives at a port city, but the era is never stated.",
      },
    });
    const submitted = await (
      await api.post(`/api/v1/stories/${story.id}/submit`, { headers })
    ).json();

    const review = await api.post("/api/v1/moderation/reviews", {
      headers: { Authorization: `Bearer ${mod.access_token}` },
      data: {
        target_type: "story",
        target_id: story.id,
        submission_revision: submitted.submission_revision,
        source: "human",
        decision: "needs_human",
        priority: "high",
        confidence: 0.55,
        summary: "The setting of the story is unclear.",
        reasons: [
          {
            code: "ambiguous_setting",
            severity: "high",
            evidence_excerpt: "the era is never stated",
          },
        ],
        checks: [
          { name: "setting_clarity", result: "unknown", detail: "ambiguous setting" },
        ],
        uncertainty_reason: "The text never says which century the port belongs to.",
      },
    });
    expect(review.ok(), await review.text()).toBeTruthy();

    // The queue's "Needs human" tab lists the case and opens the story page.
    await page.context().clearCookies();
    await signIn(page, moderator.email);
    await page.goto("/moderation?target_type=story&ai_status=needs_human");
    await expect(page.getByRole("heading", { name: "Review queue" })).toBeVisible();
    await page.getByRole("link", { name: title }).click();

    await expect(page.getByText("Why the AI could not decide")).toBeVisible();
    await expect(
      page
        .getByText("The text never says which century the port belongs to.")
        .first(),
    ).toBeVisible();

    await page.getByRole("button", { name: "Claim" }).click();
    await expect(page.getByRole("button", { name: "Release" })).toBeVisible();

    await page.getByLabel("Notes").fill("The chapter names the port in its second paragraph.");
    await page.getByRole("button", { name: "Add note" }).click();
    await expect(page.getByText("The chapter names the port in its second paragraph.")).toBeVisible();

    await page.getByRole("button", { name: "Approve as human" }).click();
    await expect(page.getByText("Human-resolved")).toBeVisible({ timeout: 10_000 });
  });

  test("a moderator cannot open the admin automation page", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const moderator = await registerViaApi(api, "e2e_auto_denied");
    await setRoleViaApi(api, admin.access_token, moderator.id, "moderator");

    await signIn(page, moderator.email);
    const response = await page.goto("/admin/automation");
    expect(response?.status()).toBe(404);
  });
});
