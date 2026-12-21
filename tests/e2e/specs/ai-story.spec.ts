import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  expect,
  fundWalletViaApi,
  loginViaApi,
  registerViaApi,
  signIn,
  test,
} from "../support";

test.describe("paid AI story generation", () => {
  test("the studio shows the price, the balance and blocks an unaffordable job", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_ai_ui");
    await signIn(page, account.email);

    await page.goto("/studio/ai-story");
    await page.waitForLoadState("networkidle");
    await expect(page.getByRole("heading", { name: "Write a story with AI" })).toBeVisible();
    await expect(page.getByText(/Your balance: \d+ coins/)).toBeVisible();
    await expect(page.getByText("Your balance is too low for this configuration.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Generate story" })).toBeDisabled();
    await expect(page.getByText("No AI story jobs yet.")).toBeVisible();
  });

  test("the admin can see the price matrix and runtime settings", async ({ page }) => {
    await signIn(page, process.env.E2E_ADMIN_EMAIL ?? "", process.env.E2E_ADMIN_PASSWORD ?? "");
    await page.goto("/admin/ai-stories");
    await expect(page.getByRole("heading", { name: "AI story generation" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Price per chapter" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Runtime settings" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Generation jobs" })).toBeVisible();
  });
});

test.describe("AI story generation end to end", () => {
  // The workflow finishes a job by calling the API back at `$env.KUYTU_API_BASE` (ADR-038).
  // The shared n8n instance points that variable at the development stack and the isolated test
  // stack publishes no hostname the instance can reach, so a job created here would be answered by
  // the *development* API, where the job id does not exist. The round trip therefore cannot
  // complete on the isolated stack, which sets this flag; a run against the development stack (with
  // the same variable pointing there) exercises the full path.
  test.skip(
    process.env.E2E_SKIP_AI_ROUNDTRIP === "1",
    "the shared n8n instance calls back into the development stack, not the isolated test stack",
  );

  test("a funded author generates a story that is created and submitted for review", async ({
    page,
    api,
  }) => {
    // Generation is asynchronous (the workflow posts its result back), so this test needs more
    // than the default timeout.
    test.setTimeout(180_000);
    const account = await registerViaApi(api, "e2e_ai_gen");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    await fundWalletViaApi(api, admin.access_token, account.id, 100);

    await signIn(page, account.email);
    await page.goto("/studio/ai-story");

    await page
      .getByLabel("What should the story be about?")
      .fill("Two rivals share a night shift in a rainy port city.");
    await page.getByLabel("Chapters", { exact: true }).fill("2");
    await page.getByRole("button", { name: "Generate story" }).click();

    // The page polls while a job is active; the mock n8n workflow finishes in seconds, the
    // real one needs a model call per chapter, so the assertion waits for either.
    await expect(page.getByRole("link", { name: "Open the generated story" })).toBeVisible({
      timeout: 120_000,
    });
    await expect(page.getByText("completed", { exact: true })).toBeVisible();
    await expect(page.getByText(/Your balance: \d+ coins/)).toBeVisible();

    await page.getByRole("link", { name: "Open the generated story" }).first().click();
    await expect(page.getByText("AI-generated")).toBeVisible();
  });
});
