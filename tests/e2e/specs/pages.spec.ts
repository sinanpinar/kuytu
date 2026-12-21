import type { Page } from "@playwright/test";

import {
  ADMIN_EMAIL,
  ADMIN_PASSWORD,
  createOrderViaApi,
  expect,
  loginViaApi,
  pageContent,
  publishStoryViaApi,
  registerViaApi,
  setRoleViaApi,
  signIn,
  slugify,
  test,
  unique,
} from "../support";

async function visit(page: Page, path: string, heading?: string | RegExp) {
  await page.goto(path);
  // One document, one main. A stronger statement than "visible": the staff pages once resolved the
  // same control twice (2026-11-30, CI — see `pageContent` in `support.ts`), and this is the
  // assertion that names the reason if it ever happens inside `<main>`.
  await expect(page.locator("main")).toHaveCount(1);
  await expect(page.locator("main")).toBeVisible();
  const title = page.getByRole("heading", { level: 1 }).first();
  await expect(title).toBeVisible();
  if (heading) await expect(title).toContainText(heading);

  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth > window.innerWidth + 1,
  );
  expect(overflow, `horizontal overflow on ${path}`).toBe(false);
}

/** The six published documents: path, `<h1>`, and one section anchor the page must carry. */
const LEGAL_PAGES = [
  { path: "/terms", heading: "Terms of Service", anchor: "eligibility" },
  { path: "/privacy", heading: "Privacy Policy", anchor: "cookies" },
  {
    path: "/content-rules",
    heading: "Content Rules",
    anchor: "prohibited-content",
  },
  {
    path: "/dmca",
    heading: "Copyright and DMCA Policy",
    anchor: "notice-requirements",
  },
  {
    path: "/refunds",
    heading: "Refund and Payment Policy",
    anchor: "when-we-refund",
  },
  { path: "/contact", heading: "Contact", anchor: "channels" },
] as const;

async function publishedFixture(api: Parameters<typeof registerViaApi>[0]) {
  const author = await registerViaApi(api, "e2e_pages_author");
  const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
  const title = unique("e2e_pages_story");
  const published = await publishStoryViaApi(
    api,
    author.token,
    admin.access_token,
    title,
  );
  return { author, admin, title, ...published };
}

test.describe("public pages", () => {
  test("every public route renders its heading without overflow", async ({
    page,
    api,
  }) => {
    const fixture = await publishedFixture(api);
    const storyPath = `/story/${fixture.story.id}/${slugify(fixture.title)}`;

    const categories = await (await api.get("/api/v1/categories")).json();
    const tags = await (await api.get("/api/v1/tags")).json();

    await visit(page, "/");
    await visit(page, "/stories", "Stories");
    await visit(page, "/stories?sort=oldest", "Stories");
    await visit(
      page,
      `/search?q=${encodeURIComponent(fixture.title)}`,
      "Stories",
    );
    await visit(page, "/search", "Stories");
    if (categories[0])
      await visit(page, `/category/${categories[0].slug}`, categories[0].name);
    if (tags[0]) await visit(page, `/tag/${tags[0].slug}`, tags[0].name);
    await visit(page, storyPath, fixture.title);
    await visit(
      page,
      `/story/${fixture.story.id}/${slugify(fixture.title)}/1`,
      "chapter",
    );
    await visit(
      page,
      `/author/${fixture.author.id}/${fixture.author.username}`,
      fixture.author.username,
    );
  });

  test("the slug-less story URL and a stale slug both end on the canonical URL", async ({
    page,
    api,
  }) => {
    const fixture = await publishedFixture(api);
    const canonical = `/story/${fixture.story.id}/${slugify(fixture.title)}`;

    // `/story/{id}` is a real permanent (308) move, decided in the proxy before rendering.
    // `page.goto` follows redirects, so the status is asserted through the context request.
    const shortForm = await page.request.get(`/story/${fixture.story.id}`, {
      maxRedirects: 0,
    });
    expect(shortForm.status()).toBe(308);
    expect(shortForm.headers()["location"]).toContain(canonical);

    await page.goto(`/story/${fixture.story.id}`);
    await page.waitForLoadState("networkidle");
    expect(new URL(page.url()).pathname).toBe(canonical);

    // A stale slug renders the canonical page: Next answers with a client redirect when the
    // render streams (F-20), so the assertion is the URL and the content, not the status.
    await page.goto(`/story/${fixture.story.id}/an-outdated-title`);
    await page.waitForLoadState("networkidle");
    expect(new URL(page.url()).pathname).toBe(canonical);
    await expect(
      page.getByRole("heading", { name: fixture.title, level: 1 }),
    ).toBeVisible();

    // An id that does not exist keeps answering the not-found page, never a redirect loop.
    await page.goto(`/story/999999999`);
    await expect(
      page.getByRole("heading", { name: "This page does not exist" }),
    ).toBeVisible();
  });

  test("the auth pages render their forms", async ({ page }) => {
    await visit(page, "/login", "Sign in");
    await visit(page, "/register", "Create your account");
    await visit(page, "/forgot-password", "Forgot your password");
    await visit(page, "/copyright", "Copyright");
  });

  test("the auth pages carry no site chrome, the public pages do", async ({
    page,
  }) => {
    for (const path of ["/login", "/register", "/forgot-password"]) {
      await page.goto(path);
      await expect(page.locator("main")).toBeVisible();
      // A reader typing a code gets the form only (ADR-024). Roles, not tags: `PageHeader`
      // renders a semantic `<header>` *inside* `main`, which is the page title, not navigation.
      await expect(page.getByRole("banner")).toHaveCount(0);
      await expect(page.getByRole("contentinfo")).toHaveCount(0);
    }

    await page.goto("/stories");
    await expect(page.getByRole("banner")).toBeVisible();
    await expect(page.getByRole("contentinfo")).toBeVisible();
  });

  test("the legal documents render, link to each other and stay indexable", async ({
    page,
  }) => {
    for (const entry of LEGAL_PAGES) {
      await page.goto(entry.path);
      await expect(page.locator("main")).toBeVisible();

      // One <h1> per page, and it is the document title.
      await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1);
      await expect(page.getByRole("heading", { level: 1 })).toContainText(
        entry.heading,
      );

      // The canonical URL is the page itself, and the page is indexable: a legal document that a
      // payment provider cannot find is a compliance problem, not an SEO preference.
      const canonical = page.locator('link[rel="canonical"]');
      await expect(canonical).toHaveAttribute(
        "href",
        new RegExp(`${entry.path}$`),
      );
      await expect(page.locator('meta[name="robots"]')).toHaveAttribute(
        "content",
        /index/,
      );

      // The published version and dates are on the page, not only in the metadata.
      await expect(page.getByText("Version 1.1.0")).toBeVisible();

      // The table of contents resolves to a real heading id.
      await expect(page.locator(`#${entry.anchor}`)).toHaveCount(1);

      // Every document links to the other five.
      const related = page.getByRole("navigation", {
        name: "Related documents",
      });
      await expect(related.getByRole("link")).toHaveCount(
        LEGAL_PAGES.length - 1,
      );

      // Nothing is published with a placeholder in it.
      const html = await page.content();
      expect(html).not.toMatch(/TBD|TODO|example\.com|lorem ipsum/i);

      // No horizontal overflow on a desktop viewport.
      const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth > window.innerWidth + 1,
      );
      expect(overflow, `horizontal overflow on ${entry.path}`).toBe(false);
    }
  });

  test("the sitemap lists the legal set", async ({ page }) => {
    const response = await page.request.get("/sitemap.xml");
    expect(response.status()).toBe(200);
    const xml = await response.text();

    for (const entry of LEGAL_PAGES) {
      expect(xml).toContain(`${entry.path}</loc>`);
    }
    expect(xml).toContain("/copyright</loc>");
  });

  test("the footer carries the legal column", async ({ page }) => {
    await page.goto("/");
    const footer = page.getByRole("contentinfo");
    const legal = footer.getByRole("navigation", { name: "Legal" });

    await expect(legal).toBeVisible();
    for (const entry of LEGAL_PAGES) {
      await expect(legal.getByRole("link")).toHaveCount(LEGAL_PAGES.length + 1);
      await expect(legal.locator(`a[href="${entry.path}"]`)).toHaveCount(1);
    }
    // The complaint form keeps its place next to the documents.
    await expect(
      legal.getByRole("link", { name: "Copyright complaint" }),
    ).toBeVisible();
  });

  test("the sign-up form links to the terms it asks you to accept", async ({
    page,
  }) => {
    await page.goto("/register");
    const checkbox = page.getByLabel(
      "I accept the terms of use",
    );
    await expect(checkbox).toBeVisible();

    await expect(page.locator('main a[href="/terms"]')).toBeVisible();
    await expect(page.locator('main a[href="/privacy"]')).toBeVisible();
    await expect(page.locator('main a[href="/content-rules"]')).toBeVisible();
  });

  test("the footer links to the sections the header does not carry", async ({
    page,
  }) => {
    await page.goto("/");
    const footer = page.getByRole("contentinfo");
    await expect(footer).toBeVisible();

    // Two labelled navigation landmarks: discovery and legal.
    await expect(footer.getByRole("navigation").first()).toBeVisible();
    await expect(
      footer.getByRole("link", { name: "Copyright complaint" }),
    ).toBeVisible();
    await expect(
      footer.getByText(new RegExp(`© ${new Date().getFullYear()}`)),
    ).toBeVisible();

    await footer.getByRole("link", { name: "Copyright complaint" }).click();
    await expect(page).toHaveURL(/\/copyright/);
    // The chrome stays: the reader is still inside the site.
    await expect(page.getByRole("banner")).toBeVisible();
    await expect(page.getByRole("contentinfo")).toBeVisible();
  });
});

test.describe("signed-in pages", () => {
  test("account, money, studio and order detail render", async ({
    page,
    api,
  }) => {
    const author = await registerViaApi(api, "e2e_pages_user");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const title = unique("e2e_pages_mine");
    const published = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      title,
    );
    await signIn(page, author.email);

    await visit(page, "/account", "Your account");
    // The overview's tiles are links to the surfaces they summarise (ADR-139).
    await expect(pageContent(page).getByRole("link", { name: /Wallet balance/ })).toBeVisible();
    await expect(pageContent(page).getByRole("link", { name: /Saved stories/ })).toBeVisible();
    await visit(page, "/account/settings", "Account settings");
    await visit(page, "/account/library", "Library");
    await visit(page, "/account/notifications", "Notifications");
    await visit(page, "/account/blocked", "Blocked users");

    await visit(page, "/wallet", "Wallet");
    await visit(page, "/wallet/buy-coins", "Buy coins");
    await visit(page, "/orders", "Orders");
    await visit(page, "/subscription", "Subscription");

    await visit(page, "/studio", "Author studio");
    // A status chip is a real filter: the author has a published story and no draft (ADR-139).
    await visit(page, "/studio?status=draft", "Author studio");
    await expect(pageContent(page).getByText("No stories with this status")).toBeVisible();
    await visit(page, "/studio/ai-story", "AI");
    await visit(page, "/studio/earnings", "Earnings");
    await visit(page, "/studio/story/new", "New story");
    await visit(page, `/studio/story/${published.story.id}`, title);
    await visit(
      page,
      `/studio/story/${published.story.id}/chapter/${published.chapter.id}`,
      "Edit chapter",
    );
    await visit(
      page,
      `/studio/story/${published.story.id}/chapter/new`,
      "New chapter",
    );

    const order = await api.post("/api/v1/orders", {
      headers: { Authorization: `Bearer ${author.token}` },
      data: {
        order_type: "coin_purchase",
        coins: 5,
        idempotency_key: unique("e2e_pages_order"),
        auto_renew: false,
        provider: "mock",
      },
    });
    expect(order.ok(), await order.text()).toBeTruthy();
    const body = await order.json();
    await visit(page, `/orders/${body.order.id}`, "Order");
  });
});

test.describe("moderation pages", () => {
  test("every moderation route renders for a moderator", async ({
    page,
    api,
  }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const moderator = await registerViaApi(api, "e2e_pages_mod");
    await setRoleViaApi(api, admin.access_token, moderator.id, "moderator");

    const title = unique("e2e_pages_case");
    const published = await publishStoryViaApi(
      api,
      moderator.token,
      admin.access_token,
      title,
    );
    await signIn(page, moderator.email);

    await visit(page, "/moderation");
    // The queue's order control is one labelled group of link chips (ADR-141).
    await expect(pageContent(page).getByRole("navigation", { name: "Order" })).toBeVisible();
    await visit(page, `/moderation/story/${published.story.id}`);
    await expect(pageContent(page).getByRole("link", { name: "View public page" })).toBeVisible();
    await visit(page, `/moderation/chapter/${published.chapter.id}`);
    await visit(page, "/moderation/reports/content");
    await visit(page, "/moderation/reports/copyright");
    await visit(page, "/moderation/reports/error");
    await visit(page, "/moderation/banned-terms");
    await visit(page, `/moderation/users/${moderator.id}`);

    // The moderation area has no horizontal overflow on a phone either.
    await page.setViewportSize({ width: 390, height: 844 });
    await visit(page, "/moderation");
    await visit(page, `/moderation/story/${published.story.id}`);
    await visit(page, "/moderation/reports/content");
    await visit(page, "/moderation/banned-terms");
  });

  test("the report triage filters are links that keep the rest of the query", async ({
    page,
    api,
  }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const moderator = await registerViaApi(api, "e2e_pages_rep");
    await setRoleViaApi(api, admin.access_token, moderator.id, "moderator");
    await signIn(page, moderator.email);

    await visit(page, "/moderation/reports/content");
    // Each kind offers only the lifecycle values its own validator accepts: a content report is
    // never taken down, an error report is never "reviewing" (ADR-112 / service::moderation).
    await expect(page.getByRole("link", { name: "Resolved", exact: true })).toBeVisible();
    await expect(page.getByRole("link", { name: "Takedown", exact: true })).toHaveCount(0);

    // A chip is a link: clicking it writes the filter into the URL and marks itself current. The
    // chip is scoped to its own nav — the active-filter pill below carries the same visible label
    // (with a "Remove filter:" accessible name) so an unscoped query matches two links.
    const aiTabs = page.getByRole("navigation", { name: "Case" });
    await aiTabs.getByRole("link", { name: "Needs human", exact: true }).click();
    await expect(page).toHaveURL(/ai_status=needs_human/);
    await expect(aiTabs.getByRole("link", { name: "Needs human", exact: true })).toHaveAttribute(
      "aria-current",
      "page",
    );
    await expect(page.getByRole("link", { name: "Remove filter: Needs human" })).toBeVisible();
    await expect(page.getByText("Active filters")).toBeVisible();

    // ... and it keeps the filters already applied.
    await page.getByRole("link", { name: "Oldest first", exact: true }).click();
    await expect(page).toHaveURL(/sort=oldest/);
    await expect(page).toHaveURL(/ai_status=needs_human/);
    await expect(page.getByRole("link", { name: "Remove filter: Oldest first" })).toBeVisible();

    // A pill removes only its own value; "Clear filters" drops every one.
    await page.getByRole("link", { name: "Remove filter: Oldest first" }).click();
    await expect(page).not.toHaveURL(/sort=oldest/);
    await expect(page).toHaveURL(/ai_status=needs_human/);
    await page.getByRole("link", { name: "Clear filters" }).first().click();
    await expect(page).not.toHaveURL(/ai_status|sort=/);

    // The total is real, not a guess: `?chapter_id=<nothing>` matches no report, and "of 0" is a
    // number the page can only have read from `X-Total-Count` (a missing header renders "?").
    await visit(page, "/moderation/reports/error?chapter_id=99999999");
    await expect(page.getByText(/Showing 0–0 of 0 cases/)).toBeVisible();

    // A chip keeps a filter it cannot draw as one: `chapter_id` is a deep link, not a chip.
    await page.getByRole("link", { name: "Fixed", exact: true }).click();
    await expect(page).toHaveURL(/chapter_id=99999999/);
    await expect(page).toHaveURL(/status=fixed/);

    await visit(page, "/moderation/reports/copyright");
    await expect(page.getByRole("link", { name: "Takedown", exact: true })).toBeVisible();
    await visit(page, "/moderation/reports/error");
    await expect(page.getByRole("link", { name: "Fixed", exact: true })).toBeVisible();
    await expect(page.getByRole("link", { name: "Reviewing", exact: true })).toHaveCount(0);
  });
});

test.describe("admin pages", () => {
  test("every admin route renders for an admin", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const author = await registerViaApi(api, "e2e_pages_target");
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);

    await visit(page, "/admin");
    await visit(page, "/admin/orders");
    await visit(page, "/admin/subscriptions");
    await visit(page, "/admin/plans");
    await visit(page, "/admin/payouts");
    await visit(page, "/admin/ads");
    await visit(page, `/admin/users/${author.id}`);
    await visit(page, "/admin/ai-stories");
    await visit(page, "/admin/automation");
    expect(admin.user.role).toBe("admin");
  });

  /**
   * The order and subscription lists page honestly (ADR-115).
   *
   * Both used to fetch a flat 50 rows with no `skip`, no total and no pager: row 51 of the money
   * history was unreachable. Now the total travels in `X-Total-Count`, the pages say "1–50 of N",
   * and a page link has to keep the operator's filters and column sort — dropping either would
   * silently re-scope the list the operator is looking at.
   */
  test("the order and subscription lists page with a total", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const buyer = await registerViaApi(api, "e2e_pages_orders");
    await createOrderViaApi(api, buyer.token);
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);

    // The total is on the page, not just in the header: `limit: 50` hides it from the operator.
    await visit(page, "/admin/orders");
    await expect(page.getByRole("heading", { name: "Orders", level: 2 })).toBeVisible();
    await expect(pageContent(page).getByText(/^[\d,]+–[\d,]+ of [\d,]+$/)).toBeVisible();

    // A page link carries the filter and the sort, so page 2 is the same list, further down.
    await visit(page, "/admin/orders?status=pending&sort=amount&order=asc&skip=50");
    const previous = page.getByRole("link", { name: "Previous" });
    await expect(previous).toBeVisible();
    const href = await previous.getAttribute("href");
    expect(href).toContain("status=pending");
    expect(href).toContain("sort=amount");
    expect(href).toContain("order=asc");

    // Subscriptions page the same way, and an empty page past the end says so.
    await visit(page, "/admin/subscriptions");
    await visit(page, "/admin/subscriptions?skip=500");
    await expect(page.getByText("This page is past the last one.", { exact: false })).toBeVisible();
  });

  /**
   * The status filters offer values the column accepts, and print words (ADR-115).
   *
   * `/admin/orders` offered `cancelled`, which `ck_orders_status` rejects, so picking it answered
   * an empty table; `created` and `chargeback` were missing. The options are now derived from the
   * same map that renders the badges, and both selects show the label rather than the enum.
   */
  test("the order and subscription status filters match the database", async ({ page, api }) => {
    await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);

    await visit(page, "/admin/orders");
    await expect(page.getByRole("heading", { name: "Orders", level: 2 })).toBeVisible();
    await pageContent(page).getByLabel("Status").click();
    const orderOptions = await page.getByRole("option").allInnerTexts();
    expect(orderOptions).not.toContain("Cancelled");
    expect(orderOptions).toContain("Chargeback");
    expect(orderOptions).toContain("Created");
    expect(orderOptions).toContain("Paid");
    await page.keyboard.press("Escape");

    await visit(page, "/admin/subscriptions");
    await pageContent(page).getByLabel("Status").click();
    const subscriptionOptions = await page.getByRole("option").allInnerTexts();
    expect(subscriptionOptions).toContain("Past due");
    expect(subscriptionOptions).not.toContain("past_due");
    expect(subscriptionOptions).toContain("Cancelled");
  });

  /**
   * The audit log is filtered from its own page, and the options are words (ADR-117).
   *
   * `action` and `target_type` were enforced server-side since ADR-116 but nothing on the page set
   * them — the shape `chapter_id` had on the report lists before ADR-113. The option list is
   * generated from the API's writer calls, so a select that prints `order_manual_approve` (rather
   * than "Order approved manually") means the label map lost an entry.
   */
  test("the audit log filters by action and target", async ({ page, api }) => {
    await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);

    await visit(page, "/admin");
    await pageContent(page).getByLabel("Action").click();
    const actions = await page.getByRole("option").allInnerTexts();
    expect(actions).toContain("Order approved manually");
    expect(actions).toContain("Wallet adjusted");
    expect(actions).not.toContain("order_manual_approve");
    await page.keyboard.press("Escape");

    // An action nothing has ever written: the page says so instead of claiming the log is empty.
    await visit(page, "/admin?action=not_a_real_action");
    await expect(pageContent(page).getByText("No entry matches these filters.")).toBeVisible();
    const pill = pageContent(page).getByRole("link", {
      name: "Remove filter: not_a_real_action",
    });
    await expect(pill).toBeVisible();

    // Removing the pill returns the unfiltered log, which always has a total on a running stack.
    await pill.click();
    await expect(page).toHaveURL(/\/admin(\?.*)?$/);
    await expect(pageContent(page).getByText(/^[\d,]+–[\d,]+ of [\d,]+$/)).toBeVisible();
    await expect(pageContent(page).getByText("No entry matches these filters.")).toHaveCount(0);
  });

  /**
   * The order list is filtered by type, and filtering keeps the sort (ADR-118).
   *
   * `order_type` has been enforced by the API since ADR-111 — a closed set, `422` for anything else
   * — and the page never sent it. Writing the spec exposed a second defect: the filter form carried
   * no hidden `sort`/`order`, so an operator who clicked a column and then submitted the filter lost
   * the ordering, the same silent re-scope ADR-115 fixed on the pager links.
   */
  test("the order list filters by type and keeps the sort", async ({ page, api }) => {
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    // The pager only renders over a non-empty list, so the spec creates the row it pages through
    // (ADR-116's rule) instead of relying on whatever an earlier run left behind.
    const buyer = await registerViaApi(api, "e2e_orders_type");
    await createOrderViaApi(api, buyer.token);
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);
    expect(admin.user.role).toBe("admin");

    await visit(page, "/admin/orders");
    await pageContent(page).getByLabel("Type").click();
    const types = await page.getByRole("option").allInnerTexts();
    expect(types).toContain("Coin purchase");
    expect(types).toContain("Subscription");
    expect(types).not.toContain("coin_purchase");
    await page.keyboard.press("Escape");

    // The pager keeps the filter: a page link that dropped it would re-scope the list.
    await visit(page, "/admin/orders?order_type=coin_purchase&skip=50&limit=50");
    const previous = page.getByRole("link", { name: "Previous" });
    await expect(previous).toBeVisible();
    expect(await previous.getAttribute("href")).toContain("order_type=coin_purchase");

    // Submitting the filter form must not drop the ordering the table was clicked into.
    await visit(page, "/admin/orders?sort=amount&order=asc");
    await pageContent(page).getByLabel("Type").click();
    await page.getByRole("option", { name: "Subscription" }).click();
    await pageContent(page).getByRole("button", { name: "Filter" }).click();
    await expect(page).toHaveURL(/order_type=subscription/);
    await expect(page).toHaveURL(/sort=amount/);
    await expect(page).toHaveURL(/order=asc/);
  });

  /**
   * The five staff lists report a total, and their pages keep the table's sort (ADR-116).
   *
   * `/admin` (the audit log), `/admin/plans`, `/admin/payouts`, `/admin/ads` and
   * `/moderation/banned-terms` used to fetch a flat page with no count, so the operator could not
   * tell the last page from the first of many; `/admin/subscription-plans` did not even honour
   * `skip`. The range line and a page link's `href` are the two things a reader can check without a
   * fixture, and the sort is the one thing a pager can silently drop.
   */
  test("the staff lists page with a total", async ({ page, api }) => {
    await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    await signIn(page, ADMIN_EMAIL, ADMIN_PASSWORD);

    // The audit log is written by every admin act, so it is never empty on a running stack.
    await visit(page, "/admin");
    await expect(pageContent(page).getByText(/^[\d,]+–[\d,]+ of [\d,]+$/)).toBeVisible();

    await visit(page, "/admin/plans");
    await expect(pageContent(page).getByText(/^[\d,]+–[\d,]+ of [\d,]+$/)).toBeVisible();

    // A page link carries the sort it was clicked under; dropping it would re-sort the log.
    await visit(page, "/admin?sort=action&order=asc&skip=50");
    const previous = page.getByRole("link", { name: "Previous" });
    await expect(previous).toBeVisible();
    const href = await previous.getAttribute("href");
    expect(href).toContain("sort=action");
    expect(href).toContain("order=asc");

    // The payout filter prints words, not the enum it stores.
    await visit(page, "/admin/payouts");
    await pageContent(page).getByLabel("Status").click();
    const statusOptions = await page.getByRole("option").allInnerTexts();
    expect(statusOptions).toContain("Pending");
    expect(statusOptions).not.toContain("pending");
    await page.keyboard.press("Escape");
  });
});

test.describe("mobile layout", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("key pages do not scroll horizontally on a phone", async ({
    page,
    api,
  }) => {
    const fixture = await publishedFixture(api);
    const storyPath = `/story/${fixture.story.id}/${slugify(fixture.title)}`;

    await visit(page, "/");
    await visit(page, "/stories", "Stories");
    await visit(page, storyPath, fixture.title);
    await visit(page, "/search", "Stories");
    await visit(page, "/login", "Sign in");

    await signIn(page, fixture.author.email);
    await visit(page, "/account", "Your account");
    await visit(page, "/wallet", "Wallet");
    await visit(page, "/studio", "Author studio");
    await visit(page, `/studio/story/${fixture.story.id}`, fixture.title);
  });
});

test.describe("content security policy", () => {
  /**
   * The policy and the tag are produced from one snapshot of the saved analytics integration
   * (ADR-083), so this asserts the two together. The regression it exists for: Umami Cloud serves
   * its script from `cloud.umami.is` but collects on `gateway.umami.is`, and a policy that allowed
   * only the first origin blocked every pageview while the tag itself loaded without error.
   *
   * `global-setup` enables the tracker with a throw-away website id, so the third-party origin is
   * always present here; `global-teardown` puts the saved row back.
   */
  test("every page ships one nonce and allows the tracker and its beacon", async ({
    page,
  }) => {
    const response = await page.request.get("/");
    expect(response.ok()).toBe(true);

    const csp = response.headers()["content-security-policy"] ?? "";
    expect(csp, "the CSP header is missing").not.toBe("");

    // Exactly one nonce for this response.
    const nonces = [...csp.matchAll(/'nonce-([^']+)'/g)].map(
      (match) => match[1],
    );
    expect(nonces).toHaveLength(1);
    const nonce = nonces[0];
    expect(nonce).toBeTruthy();

    expect(csp).toContain("'strict-dynamic'");
    // The script host, in `script-src`.
    expect(csp).toMatch(/script-src[^;]*https:\/\/cloud\.umami\.is/);
    // The collection host, in `connect-src`. This is the directive the old policy got wrong.
    expect(csp).toMatch(/connect-src[^;]*https:\/\/gateway\.umami\.is/);
    // The hardening that must survive any future CSP edit.
    expect(csp).toContain("object-src 'none'");
    expect(csp).toContain("frame-ancestors 'none'");

    // The tag carries that same nonce and the collection host it was built from. The DOM hides the
    // nonce (the HTML spec clears the attribute once the element is parsed), so the assertion is
    // made against the response body.
    const html = await response.text();
    expect(html).toMatch(
      new RegExp(
        `<script[^>]*src="https://cloud\\.umami\\.is/script\\.js"[^>]*nonce="${nonce}"`,
      ),
    );
    expect(html).toMatch(/data-host-url="https:\/\/gateway\.umami\.is"/);
  });

  test("the tracker loads and its beacon is not blocked", async ({ page }) => {
    // Collected from the first paint: a violation raised while the document is being parsed would
    // be missed by a listener attached afterwards.
    await page.addInitScript(() => {
      const violations: { directive: string; uri: string }[] = [];
      Object.assign(window, { __cspViolations: violations });
      document.addEventListener("securitypolicyviolation", (event) => {
        violations.push({
          directive: event.violatedDirective,
          uri: event.blockedURI,
        });
      });
    });

    await page.goto("/");
    await expect(page.locator("main")).toBeVisible();
    // The beacon is sent on load; give the tracker a moment to report and any refusal to appear.
    await page.waitForTimeout(2_000);

    const violations = await page.evaluate(
      () =>
        (window as unknown as { __cspViolations?: { uri: string }[] })
          .__cspViolations ?? [],
    );
    expect(
      violations.filter((violation) => /umami/i.test(violation.uri)),
      `a CSP violation blocked the analytics beacon: ${JSON.stringify(violations)}`,
    ).toEqual([]);
  });
});
