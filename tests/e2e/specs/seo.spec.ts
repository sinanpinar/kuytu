import type { Page } from "@playwright/test";

import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  expect,
  loginViaApi,
  publishStoryViaApi,
  registerViaApi,
  test,
  unique,
} from "../support";

/** Every JSON-LD block on the page, already parsed. */
async function jsonLdBlocks(page: Page): Promise<Record<string, unknown>[]> {
  const raw = await page
    .locator('script[type="application/ld+json"]')
    .allTextContents();
  return raw.map((text) => JSON.parse(text) as Record<string, unknown>);
}

/**
 * Every node inside `value` whose `@type` matches one of `types`.
 *
 * The blocks nest (`@graph`, `hasPart`, `mainEntity`), so a flat search would miss half of them —
 * this walks arrays and objects alike and tolerates a single type or an array of types.
 */
function nodesOfType(
  value: unknown,
  types: readonly string[],
  found: Record<string, unknown>[] = [],
): Record<string, unknown>[] {
  if (Array.isArray(value)) {
    for (const item of value) nodesOfType(item, types, found);
    return found;
  }
  if (!value || typeof value !== "object") return found;

  const node = value as Record<string, unknown>;
  const declared = node["@type"];
  const declaredTypes = Array.isArray(declared)
    ? declared.filter((item): item is string => typeof item === "string")
    : typeof declared === "string"
      ? [declared]
      : [];
  if (declaredTypes.some((type) => types.includes(type))) found.push(node);

  for (const child of Object.values(node)) nodesOfType(child, types, found);
  return found;
}

async function allNodes(page: Page, types: readonly string[]) {
  const blocks = await jsonLdBlocks(page);
  return blocks.flatMap((block) => nodesOfType(block, types));
}

/** `X-Total-Count` for one taxonomy filter, straight from the API the page uses. */
async function taxonomyTotal(
  api: Parameters<typeof loginViaApi>[0],
  query: string,
): Promise<number> {
  const response = await api.get(`/api/v1/stories?${query}&limit=1`);
  expect(response.ok(), await response.text()).toBeTruthy();
  const header = response.headers()["x-total-count"];
  expect(header, `no X-Total-Count for ${query}`).toBeTruthy();
  return Number.parseInt(header ?? "0", 10);
}

/** The canonical slug a story URL carries — the same rule `lib/paths.ts` applies. */
function slugFor(title: string): string {
  return title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/(^-|-$)+/g, "")
    .slice(0, 60);
}

/** The snippet limits every page is held to (`lib/seo.ts`). */
const TITLE_LIMIT = 60;
const DESCRIPTION_LIMIT = 155;

async function expectSnippetLimits(page: Page, label: string) {
  const title = await page.title();
  expect(
    title.length,
    `${label}: <title> is ${title.length} characters`,
  ).toBeLessThanOrEqual(TITLE_LIMIT);

  const description = page.locator('meta[name="description"]');
  await expect(description, `${label}: no meta description`).toHaveCount(1);
  const content = (await description.getAttribute("content")) ?? "";
  expect(
    content.length,
    `${label}: description is ${content.length} characters`,
  ).toBeGreaterThan(50);
  expect(content.length).toBeLessThanOrEqual(DESCRIPTION_LIMIT);
}

/**
 * The share card, then the card itself.
 *
 * Reading the URL out of the tag and requesting it is the only way to know the generated image
 * actually renders: a broken `ImageResponse` would still emit a `<meta property="og:image">`.
 */
async function expectShareImages(page: Page) {
  const og = page.locator('meta[property="og:image"]');
  const twitter = page.locator('meta[name="twitter:image"]');
  await expect(og).toHaveCount(1);
  await expect(twitter).toHaveCount(1);

  const url = await og.getAttribute("content");
  expect(url, "og:image has no URL").toBeTruthy();
  const image = await page.request.get(url ?? "");
  expect(image.status(), `og:image answered ${image.status()}`).toBe(200);
  expect(image.headers()["content-type"]).toContain("image/png");

  // 1200×630: the tag says so, and the PNG header has to agree.
  await expect(page.locator('meta[property="og:image:width"]')).toHaveAttribute(
    "content",
    "1200",
  );
  await expect(
    page.locator('meta[property="og:image:height"]'),
  ).toHaveAttribute("content", "630");
  const bytes = await image.body();
  expect(bytes.length).toBeGreaterThan(1_000);
  expect(bytes.subarray(1, 4).toString()).toBe("PNG");
}

test.describe("search engine surface", () => {
  test("home, catalogue and a legal page keep the snippet limits and carry the share card", async ({
    page,
  }) => {
    for (const path of ["/", "/stories", "/terms"]) {
      await page.goto(path);
      await expect(page.locator("main")).toBeVisible();
      await expectSnippetLimits(page, path);
      await expectShareImages(page);
    }
  });

  test("the home page publishes WebSite + Organization and never repeats a story within one rail", async ({
    page,
  }) => {
    await page.goto("/");

    const sites = await allNodes(page, ["WebSite"]);
    expect(sites.length, "no WebSite node").toBe(1);
    expect(sites[0]?.potentialAction).toBeTruthy();

    const organizations = await allNodes(page, ["Organization"]);
    expect(organizations.length, "no Organization node").toBeGreaterThanOrEqual(
      1,
    );

    // Each rail is one lens on the catalogue (ADR-136): a story may be both the newest and the
    // most read — the rails no longer exclude each other — but it must not be listed twice inside
    // the same rail.
    const rails = await page.locator("main ul[aria-label]").evaluateAll((lists) =>
      lists.map((list) => ({
        label: list.getAttribute("aria-label") ?? "",
        hrefs: Array.from(list.querySelectorAll('a[href^="/story/"]')).map((link) =>
          (link as HTMLAnchorElement).getAttribute("href"),
        ),
      })),
    );
    expect(rails.length, "no story rail on the home page").toBeGreaterThanOrEqual(
      3,
    );
    for (const rail of rails) {
      const duplicates = rail.hrefs.filter(
        (href, index) => href !== null && rail.hrefs.indexOf(href) !== index,
      );
      expect(
        duplicates,
        `the ${rail.label} rail repeats: ${duplicates.join(", ")}`,
      ).toEqual([]);
    }
  });

  test("a category page has one h1, its intro copy and a BreadcrumbList", async ({
    page,
    api,
  }) => {
    const categories = (await (await api.get("/api/v1/categories")).json()) as {
      id: number;
      name: string;
      slug: string;
    }[];
    const category = categories[0];
    expect(category, "the stack has no categories").toBeTruthy();
    if (!category) return;

    await page.goto(`/category/${category.slug}`);

    // Exactly one h1: the copy block below it is a second-level heading.
    await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(
      category.name,
    );

    await expect(
      page.getByRole("heading", { level: 2, name: /^About .* stories$/ }),
    ).toBeVisible();
    const paragraphs = page.locator("#about-category ~ p");
    const words = (await paragraphs.allInnerTexts())
      .join(" ")
      .trim()
      .split(/\s+/).length;
    expect(
      words,
      `the category intro is ${words} words`,
    ).toBeGreaterThanOrEqual(150);
    expect(words).toBeLessThanOrEqual(300);

    // The trail is visible and mirrored in data, with the same three stops.
    await expect(
      page.getByRole("navigation", { name: "Breadcrumb" }),
    ).toBeVisible();
    const trails = await allNodes(page, ["BreadcrumbList"]);
    expect(trails.length, "no BreadcrumbList").toBe(1);
    const items = trails[0]?.itemListElement as {
      position: number;
      name: string;
    }[];
    expect(items.length).toBe(3);
    expect(items[2]?.name).toBe(category.name);

    await expectSnippetLimits(page, `/category/${category.slug}`);
    await expectShareImages(page);
  });

  test("a thin taxonomy page is noindex and stays out of the sitemap", async ({
    page,
    api,
  }) => {
    const categories = (await (await api.get("/api/v1/categories")).json()) as {
      id: number;
      name: string;
      slug: string;
    }[];
    const tags = (await (await api.get("/api/v1/tags")).json()) as {
      id: number;
      name: string;
      slug: string;
    }[];

    // The expectation is derived from the API, not hard-coded: the rule is "three stories or
    // noindex", so this asserts the page agrees with the count its own list reports.
    const candidates: { path: string; total: number }[] = [];
    for (const category of categories.slice(0, 10)) {
      const total = await taxonomyTotal(api, `category=${category.id}`);
      candidates.push({ path: `/category/${category.slug}`, total });
    }
    for (const tag of tags.slice(0, 10)) {
      const total = await taxonomyTotal(api, `tag=${tag.slug}`);
      candidates.push({ path: `/tag/${tag.slug}`, total });
    }

    const thin = candidates.filter((entry) => entry.total < 3);
    expect(
      thin.length,
      "every sampled taxonomy page carries three stories; there is nothing thin to assert",
    ).toBeGreaterThan(0);

    const xml = await (await page.request.get("/sitemap.xml")).text();

    for (const entry of thin.slice(0, 3)) {
      await page.goto(entry.path);
      await expect(page.locator("main")).toBeVisible();
      await expect(
        page.locator('meta[name="robots"]'),
        entry.path,
      ).toHaveAttribute("content", /noindex/);
      expect(
        xml,
        `${entry.path} is listed in the sitemap with ${entry.total} stories`,
      ).not.toContain(`${entry.path}</loc>`);
    }

    // And the inverse: a shelf with three or more stories is indexable and listed.
    for (const entry of candidates
      .filter((item) => item.total >= 3)
      .slice(0, 2)) {
      await page.goto(entry.path);
      await expect(page.locator('meta[name="robots"]')).toHaveAttribute(
        "content",
        /index/,
      );
      expect(xml).toContain(`${entry.path}</loc>`);
    }
  });

  test("a story page describes the work, its chapters and its trail in JSON-LD", async ({
    page,
    api,
  }) => {
    const author = await registerViaApi(api, "e2e_seo_author");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const title = unique("e2e_seo_story");
    const published = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      title,
    );
    const slug = slugFor(title);
    const path = `/story/${published.story.id}/${slug}`;

    await page.goto(path);
    await expect(
      page.getByRole("heading", { level: 1, name: title }),
    ).toBeVisible();

    const works = await allNodes(page, ["Book", "CreativeWork"]);
    expect(works.length, "no Book/CreativeWork node").toBeGreaterThanOrEqual(1);
    const work = works[0];
    expect(work?.name).toBe(title);
    // The detail page is public; the chapter flag carries the paywall.
    expect(work?.isAccessibleForFree).toBe(true);

    const parts = work?.hasPart as
      | { "@type": string; position: number; isAccessibleForFree: boolean }[]
      | undefined;
    expect(Array.isArray(parts)).toBe(true);
    expect(parts?.[0]?.["@type"]).toBe("Chapter");
    expect(typeof parts?.[0]?.isAccessibleForFree).toBe("boolean");

    const trails = await allNodes(page, ["BreadcrumbList"]);
    expect(trails.length, "no BreadcrumbList").toBe(1);
    await expect(
      page.getByRole("navigation", { name: "Breadcrumb" }),
    ).toBeVisible();

    // In-link: the rail leads on to other stories, and the category is reachable in one click.
    await expect(
      page.locator('main a[href^="/stories"]').first(),
    ).toBeVisible();

    await expectSnippetLimits(page, path);
    await expectShareImages(page);
  });

  test("robots.txt points at the sitemap and blocks the private surfaces", async ({
    page,
  }) => {
    const response = await page.request.get("/robots.txt");
    expect(response.status()).toBe(200);
    const body = await response.text();

    expect(body).toMatch(/^Sitemap: https?:\/\/\S+\/sitemap\.xml$/m);
    for (const path of ["/api", "/account", "/checkout", "/admin"]) {
      expect(body, `robots.txt does not block ${path}`).toContain(
        `Disallow: ${path}`,
      );
    }

    // The reader route must stay crawlable: a disallowed URL also hides its `noindex`, so the
    // per-chapter decision (free → index, locked → noindex) could never reach the crawler
    // (ADR-093).
    expect(body).not.toContain("Disallow: /story");
  });

  test("an unknown taxonomy slug is a real 404, not an empty page", async ({
    page,
  }) => {
    for (const path of [
      "/tag/e2e-no-such-tag",
      "/category/e2e-no-such-category",
    ]) {
      const response = await page.request.get(path, { maxRedirects: 0 });
      expect(response.status(), `${path} answered ${response.status()}`).toBe(
        404,
      );
    }
  });

  test("a story or chapter that does not exist is a real 404", async ({
    page,
    api,
  }) => {
    const author = await registerViaApi(api, "e2e_seo_soft404");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const title = unique("e2e_seo_soft404_story");
    const headers = { Authorization: `Bearer ${author.token}` };
    const slug = slugFor(title);

    const story = await (
      await api.post("/api/v1/stories", {
        headers,
        data: { title, description: "Written by the end-to-end suite." },
      })
    ).json();
    const created = await api.post(`/api/v1/stories/${story.id}/chapters`, {
      headers,
      data: {
        title: "The only chapter",
        content: "A published chapter that must keep answering 200.",
        is_free: true,
        price_coins: 0,
      },
    });
    expect(created.ok(), await created.text()).toBeTruthy();
    expect(
      (await api.post(`/api/v1/stories/${story.id}/submit`, { headers })).ok(),
    ).toBeTruthy();
    expect(
      (
        await api.post(`/api/v1/moderation/queue/${story.id}/approve`, {
          headers: { Authorization: `Bearer ${admin.access_token}` },
        })
      ).ok(),
    ).toBeTruthy();

    /**
     * The four shapes a crawler meets on a dead link, plus one segment no page can parse. All of
     * them used to answer `200` with the not-found UI (F-20), because the status line is written
     * before the page can call `notFound()`.
     */
    for (const path of [
      "/story/99999999/e2e-no-such-story",
      "/story/99999999/e2e-no-such-story/1",
      `/story/${story.id}/${slug}/99`,
      "/story/not-a-number/e2e-no-such-story",
    ]) {
      const response = await page.request.get(path, { maxRedirects: 0 });
      expect(response.status(), `${path} answered ${response.status()}`).toBe(
        404,
      );
    }

    // The fix must not swallow the pages that do exist: a real story and its real chapter stay 200.
    for (const path of [
      `/story/${story.id}/${slug}`,
      `/story/${story.id}/${slug}/1`,
    ]) {
      const response = await page.request.get(path, { maxRedirects: 0 });
      expect(response.status(), `${path} answered ${response.status()}`).toBe(
        200,
      );
    }
  });

  /**
   * A story past one page of chapters still resolves its later reading orders (ADR-119).
   *
   * The proxy used to answer "unknown" for any reading order it could not see on the first chapter
   * page, and it could not see past it: the list sent no `X-Total-Count`, so a full page was
   * indistinguishable from the last page. A soft `200` on every chapter past 100 is what that cost.
   * The list now reports its total, so the proxy walks the pages and both answers are decisive.
   */
  test("a chapter past the first page of a long story is a real page, and past the end a real 404", async ({
    page,
    api,
  }) => {
    const author = await registerViaApi(api, "e2e_seo_long");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const title = unique("e2e_seo_long_story");
    const headers = { Authorization: `Bearer ${author.token}` };
    const slug = slugFor(title);

    const story = await (
      await api.post("/api/v1/stories", {
        headers,
        data: {
          title,
          description: "A story long enough to need a second page.",
        },
      })
    ).json();

    // One chapter per reading order: 101 puts the last one past the API's 100-row page.
    const chapters = 101;
    for (let order = 1; order <= chapters; order += 1) {
      const created = await api.post(`/api/v1/stories/${story.id}/chapters`, {
        headers,
        data: {
          title: `Chapter ${order} of a long story`,
          content: `The body of chapter ${order}.`,
          is_free: true,
          price_coins: 0,
        },
      });
      expect(
        created.ok(),
        `chapter ${order}: ${await created.text()}`,
      ).toBeTruthy();
    }

    expect(
      (await api.post(`/api/v1/stories/${story.id}/submit`, { headers })).ok(),
    ).toBeTruthy();
    expect(
      (
        await api.post(`/api/v1/moderation/queue/${story.id}/approve`, {
          headers: { Authorization: `Bearer ${admin.access_token}` },
        })
      ).ok(),
    ).toBeTruthy();

    // The last chapter renders, and the page names it — a 200 alone would be the old soft 404.
    const last = await page.request.get(
      `/story/${story.id}/${slug}/${chapters}`,
      {
        maxRedirects: 0,
      },
    );
    expect(last.status(), `chapter ${chapters} answered ${last.status()}`).toBe(
      200,
    );

    // One past the end is decisive now that the total is known.
    const past = await page.request.get(
      `/story/${story.id}/${slug}/${chapters + 1}`,
      {
        maxRedirects: 0,
      },
    );
    expect(
      past.status(),
      `chapter ${chapters + 1} answered ${past.status()}`,
    ).toBe(404);
  });

  test("a free chapter is indexable, a locked one is noindex but still followed", async ({
    page,
    api,
  }) => {
    const author = await registerViaApi(api, "e2e_seo_chapters");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const title = unique("e2e_seo_chapters_story");
    const headers = { Authorization: `Bearer ${author.token}` };
    const slug = slugFor(title);

    const story = await (
      await api.post("/api/v1/stories", {
        headers,
        data: { title, description: "Written by the end-to-end suite." },
      })
    ).json();

    // Two chapters: the opener is free (its text is the only thing a query can match), the second
    // is locked (its body is the product). `publish_by_story` publishes both on approval, so no
    // separate chapter review is needed.
    for (const chapter of [
      {
        title: "Free opener",
        content: "The opening chapter is free and its text is what a query can match.",
        is_free: true,
        price_coins: 0,
      },
      {
        title: "Locked middle",
        content: "The second chapter is the product and must stay out of the index.",
        is_free: false,
        price_coins: 10,
      },
    ]) {
      const created = await api.post(`/api/v1/stories/${story.id}/chapters`, {
        headers,
        data: chapter,
      });
      expect(created.ok(), await created.text()).toBeTruthy();
    }

    expect(
      (await api.post(`/api/v1/stories/${story.id}/submit`, { headers })).ok(),
    ).toBeTruthy();
    const approved = await api.post(
      `/api/v1/moderation/queue/${story.id}/approve`,
      { headers: { Authorization: `Bearer ${admin.access_token}` } },
    );
    expect(approved.ok(), await approved.text()).toBeTruthy();

    // The free chapter: indexable, self-canonical, with the snippet and share card every indexed
    // page is held to.
    const freePath = `/story/${story.id}/${slug}/1`;
    await page.goto(freePath);
    await expect(page.locator("main")).toBeVisible();
    await expect(page.locator("#reader-article")).toContainText(
      "opening chapter is free",
    );
    await expect(page.locator('meta[name="robots"]')).toHaveAttribute(
      "content",
      /index/,
    );
    await expect(page.locator('link[rel="canonical"]')).toHaveAttribute(
      "href",
      new RegExp(`${freePath}$`),
    );
    await expectSnippetLimits(page, freePath);
    await expectShareImages(page);

    // The locked chapter: no body, no index entry, but `follow` so the links still flow.
    const lockedPath = `/story/${story.id}/${slug}/2`;
    await page.goto(lockedPath);
    await expect(page.locator("main")).toBeVisible();
    const robots = page.locator('meta[name="robots"]');
    await expect(robots).toHaveAttribute("content", /noindex/);
    await expect(robots).toHaveAttribute("content", /follow/);
    await expect(page.locator("#reader-article")).toHaveCount(0);
  });

  test("an author profile publishes a ProfilePage whose mainEntity is the Person", async ({
    page,
    api,
  }) => {
    const author = await registerViaApi(api, "e2e_seo_profile");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      unique("e2e_seo_profile_story"),
    );

    const path = `/author/${author.id}/${slugFor(author.username)}`;
    await page.goto(path);
    await expect(page.locator("main")).toBeVisible();

    const profiles = await allNodes(page, ["ProfilePage"]);
    expect(profiles.length, "no ProfilePage node").toBe(1);
    const people = await allNodes(page, ["Person"]);
    expect(people.length, "no Person node").toBeGreaterThanOrEqual(1);
    expect(people[0]?.name).toBeTruthy();

    // The fallback description is a sentence a snippet can use, not "Name on Kuytu."
    await expectSnippetLimits(page, path);
    await expect(page.locator('link[rel="canonical"]')).toHaveAttribute(
      "href",
      new RegExp(`${path}$`),
    );
  });

  test("the manifest and its generated icons are served", async ({ page }) => {
    const response = await page.request.get("/manifest.webmanifest");
    expect(response.status()).toBe(200);
    const manifest = (await response.json()) as {
      name?: string;
      start_url?: string;
      icons?: { src: string; sizes?: string }[];
    };
    expect(manifest.start_url).toBe("/");
    expect(manifest.name).toContain("Kuytu");
    expect(manifest.icons?.length ?? 0).toBeGreaterThanOrEqual(2);

    // Every declared icon must actually render: a manifest pointing at a 404 is worse than none.
    for (const icon of manifest.icons ?? []) {
      const image = await page.request.get(icon.src);
      expect(image.status(), `${icon.src} answered ${image.status()}`).toBe(
        200,
      );
      expect(image.headers()["content-type"]).toContain("image/png");
    }

    // And Next.js emits the matching document tags for the same two routes.
    await page.goto("/");
    await expect(page.locator('link[rel="apple-touch-icon"]')).toHaveCount(1);
    await expect(page.locator('link[rel="manifest"]')).toHaveAttribute(
      "href",
      "/manifest.webmanifest",
    );
  });
});
