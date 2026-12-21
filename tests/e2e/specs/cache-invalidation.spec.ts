import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  expect,
  loginViaApi,
  registerViaApi,
  setRoleViaApi,
  signIn,
  slugify,
  test,
  unique,
} from "../support";

/**
 * Cache invalidation through the BFF (ADR-036).
 *
 * `catalog.ts` marks the published story list with `cacheTag("stories")` and a minutes-long cache
 * life, but nothing invalidated it, so an approval stayed invisible for a minute or more. The BFF
 * tunnel now expires the tags a successful mutation dirties.
 *
 * This spec is the regression guard: it warms the list, approves through the UI (so the mutation
 * crosses the tunnel), and asserts the story is visible on the very next visit. Without the
 * invalidation it fails, because the cached list is still served.
 */
test.describe("cache invalidation", () => {
  test("an approval through the UI shows up on the catalogue immediately", async ({
    page,
    api,
  }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const author = await registerViaApi(api, "e2e_cache_author");
    const moderator = await registerViaApi(api, "e2e_cache_mod");
    await setRoleViaApi(api, admin.access_token, moderator.id, "moderator");

    // 1. Warm the cached catalogue before the story exists.
    await page.goto("/stories");
    await expect(
      page.getByRole("heading", { name: "Stories", exact: true }),
    ).toBeVisible();

    // 2. The author submits a story that is waiting for review.
    const title = unique("e2e_cache_story");
    const headers = { Authorization: `Bearer ${author.token}` };
    const story = await (
      await api.post("/api/v1/stories", { headers, data: { title } })
    ).json();
    await api.post(`/api/v1/stories/${story.id}/chapters`, {
      headers,
      data: {
        title: `${title} — chapter 1`,
        content: "A chapter waiting for review.",
      },
    });
    await api.post(`/api/v1/stories/${story.id}/submit`, { headers });

    // It is not in the catalogue yet (it is still a draft under review).
    await page.goto("/stories");
    await expect(page.getByRole("link", { name: title })).toHaveCount(0);

    // 3. Approve through the UI, which routes the mutation through the BFF tunnel.
    await page.context().clearCookies();
    await signIn(page, moderator.email);
    await page.goto("/moderation?sort=newest");
    await page.waitForLoadState("networkidle");

    const row = page
      .locator("li")
      .filter({ has: page.getByRole("link", { name: title }) });
    await row.getByRole("button", { name: "Approve" }).click();
    await page.getByRole("button", { name: "Approve" }).last().click();
    await expect(page.getByText("The story is published.")).toBeVisible();

    // 4. The catalogue reflects the approval on the next visit, not a minute later.
    await page.goto("/stories");
    await expect(page.getByRole("link", { name: title })).toBeVisible({
      timeout: 10_000,
    });

    // ... and the reader-facing page resolves the same story.
    const detail = await page.goto(`/story/${story.id}/${slugify(title)}`);
    expect(detail?.status()).toBe(200);
  });

  test("a bulk taxonomy detach clears the cached catalogue immediately", async ({
    page,
    api,
  }) => {
    // ADR-040: the detach rewrites the categories of *published* stories. `/category/<slug>` is a
    // cached read (`getStories` → `getStoriesPage` → `cacheTag("stories")`, plus `categories` for
    // the slug), so without the BFF mapping this page keeps listing the story for a long while.
    // The story *detail* page is not used here: `getStory` is `cache: "no-store"`.
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);

    // The category is created through the UI so the mutation crosses the BFF tunnel — a category
    // created straight through the API never enters the cached `categories` list, and the slug
    // would 404 here before the detach is even reached.
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    await page.goto("/admin/taxonomy");
    const name = unique("e2e_detach_cache");
    const slug = name.replace(/_/g, "-").toLowerCase();
    await page.getByLabel("Name").first().fill(name);
    await page.getByRole("button", { name: "Add category" }).click();
    await expect(page.getByText("The record was created.")).toBeVisible();

    const adminHeaders = { Authorization: `Bearer ${admin.access_token}` };
    const listResponse = await api.get("/api/v1/admin/categories?limit=100", {
      headers: adminHeaders,
    });
    const categoryId = (await listResponse.json()).find(
      (row: { slug: string }) => row.slug === slug,
    ).id as number;

    const author = await registerViaApi(api, "e2e_detach_cache_author");
    const authorHeaders = { Authorization: `Bearer ${author.token}` };
    const title = unique("e2e_detach_cache_story");
    const story = await (
      await api.post("/api/v1/stories", {
        headers: authorHeaders,
        data: { title, category_ids: [categoryId] },
      })
    ).json();
    await api.post(`/api/v1/stories/${story.id}/chapters`, {
      headers: authorHeaders,
      data: {
        title: `${title} — chapter 1`,
        content: "A chapter that will be published.",
      },
    });
    await api.post(`/api/v1/stories/${story.id}/submit`, {
      headers: authorHeaders,
    });
    await api.post(`/api/v1/moderation/queue/${story.id}/approve`, {
      headers: adminHeaders,
    });

    // 1. Warm the cached category page while the story still carries the category.
    await page.goto(`/category/${slug}`);
    await expect(page.getByRole("link", { name: title }).first()).toBeVisible();

    // 2. Detach through the UI, so the mutation crosses the BFF tunnel.
    await page.goto("/admin/taxonomy");
    const row = page.locator("tr", { hasText: slug });
    await expect(row).toBeVisible();
    await row.getByRole("button", { name: "Remove from stories" }).click();
    await page
      .getByRole("button", { name: "Remove from stories" })
      .last()
      .click();
    await expect(page.getByText("Removed from the stories.")).toBeVisible();

    // 3. The cached read is stale-free on the very next visit.
    await page.goto(`/category/${slug}`);
    await expect(page.getByRole("link", { name: title })).toHaveCount(0);
  });

  test("a network slot edit reaches the rendered slot immediately", async ({
    page,
    api,
  }) => {
    // The network slot list is a cached server read (`getAdSlots` → `cacheTag("ads")`, ADR-143).
    // Saving a placement in Admin → Advertising goes through the BFF tunnel; without the `ads` tag
    // in the invalidation map the old frame URL stays on every page for the whole cache life.
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const adminHeaders = { Authorization: `Bearer ${admin.access_token}` };

    // Warm every cached read, and make sure the default placements exist (the first delivery read
    // seeds them).
    expect((await page.request.get("/")).status()).toBe(200);
    const placements: {
      id: number;
      location: string;
      provider: string | null;
      zone_id: string | null;
    }[] = await (
      await api.get("/api/v1/admin/ad-placements", { headers: adminHeaders })
    ).json();
    const hero = placements.find((row) => row.location === "home_hero");
    expect(
      hero,
      "the home_hero placement must exist after the first delivery read",
    ).toBeTruthy();

    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    const save = (body: Record<string, unknown>) =>
      page.evaluate(
        async ({ id, payload }) => {
          const response = await fetch(
            `/api/proxy/api/v1/admin/ad-placements/${id}`,
            {
              method: "PATCH",
              headers: { "content-type": "application/json" },
              body: JSON.stringify(payload),
            },
          );
          return response.status;
        },
        { id: hero!.id, payload: body },
      );

    const zone = "6116966";
    try {
      // 1. Save a zone on the hero placement through the tunnel, the way the panel does.
      expect(await save({ provider: "exoclick", zone_id: zone })).toBe(200);
      // 2. The very next render carries the new zone in the slot configuration it hands the client.
      //    The frame itself is mounted client-side (ADR-131), so the payload is the server's half.
      const html = await (await page.request.get("/")).text();
      expect(html).toContain(`idzone=${zone}`);
    } finally {
      // 3. Restore the seeded shape, so no later spec inherits a zone on a shared stack.
      expect(
        await save({ provider: hero!.provider, zone_id: hero!.zone_id }),
      ).toBe(200);
    }
  });
});
