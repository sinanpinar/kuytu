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

/**
 * The content security policy the document surface answers with.
 *
 * Parsed into a directive → tokens map, because the assertions below are about *one* directive and
 * a substring search over the whole header cannot tell `frame-src 'self' https://a.magsrv.com` from
 * a source that leaked into `connect-src`.
 */
function parseCsp(raw: string): Map<string, string[]> {
  const directives = new Map<string, string[]>();
  for (const part of raw.split(";")) {
    const [name, ...sources] = part.trim().split(/\s+/);
    if (name) directives.set(name, sources);
  }
  return directives;
}

test.describe("the ad surface stays narrow and lets an ad click navigate", () => {
  /**
   * The invariant ADR-124 bought, asserted without a configured zone.
   *
   * The whole reason the integration uses the vendor's iFrame tag instead of its "recommended"
   * asynchronous one is that a framed document carries its own policy: our `img-src` and
   * `connect-src` never have to mention the network. If a future change widens either of those, an
   * ad would start loading scripts and pixels in *our* origin's context — the thing the frame was
   * chosen to prevent. This spec is the regression guard for that.
   */
  test("an ad frame never widens img-src, connect-src or script-src", async ({
    page,
  }) => {
    const response = await page.request.get("/");
    expect(response.status()).toBe(200);

    const header = response.headers()["content-security-policy"];
    expect(header, "the document surface must answer with a CSP").toBeTruthy();
    const csp = parseCsp(header);

    /**
     * COOP must let a window we open navigate (ADR-127).
     *
     * `same-origin` severs the `opener` link on every window the page opens, and the ad network's
     * click handler depends on exactly that: it opens a named placeholder and then assigns its
     * `location.href`. Under the stricter value the click is still recorded but the reader is left
     * on a blank tab — measured, not theorised. And the stricter value bought nothing here anyway:
     * `crossOriginIsolated` also needs `Cross-Origin-Embedder-Policy`, which we do not send.
     */
    expect(response.headers()["cross-origin-opener-policy"]).toBe(
      "same-origin-allow-popups",
    );

    // The policy must still be the strict one: no wildcard, no scheme-only source. `img-src` is
    // asserted exactly above, and its own two sources (`data:`, `blob:`) are deliberate; the loop
    // covers the directives where a bare scheme *would* be a widening.
    expect(csp.get("default-src")).toEqual(["'self'"]);
    expect(csp.get("img-src")).toEqual(["'self'", "data:", "blob:"]);

    for (const directive of ["connect-src", "script-src"]) {
      for (const source of csp.get(directive) ?? []) {
        expect(
          source,
          `${directive} must not carry a wildcard or a bare scheme`,
        ).not.toMatch(/^(\*|https?:)$/);
      }
    }

    // `frame-src` is either absent (no network configured) or `'self' https:` — and the second
    // form names **no vendor**, which is the whole point (ADR-126): an allowlist built from one
    // network's source is always one campaign short, because the network also frames the
    // advertiser's landing page and that domain belongs to somebody else and changes per
    // impression. The guarantee this asserts is therefore the inverse of a host list: the policy
    // must never REGAIN a vendor name, and must never widen any other directive.
    const frameSrc = csp.get("frame-src");
    if (frameSrc) {
      expect(frameSrc).toEqual(["'self'", "https:"]);
      for (const source of frameSrc) {
        expect(source).not.toMatch(/\.(com|net|org|io)$/);
      }
    }
  });

  /**
   * The rendered slot, when a zone is actually configured.
   *
   * Skipped rather than asserted empty when `AD_NETWORK` is off: an unconfigured deployment is a
   * valid, documented state (the slot renders nothing), and a spec that demanded an iframe there
   * would force CI to carry a live zone id. Which network fills the slot comes from
   * Admin -> Advertising, so this spec only asserts the *shape* of whatever is configured.
   */
  test("a configured zone renders one fixed-size framed ad", async ({
    page,
    api,
  }) => {
    test.skip(
      (process.env.AD_NETWORK ?? "") !== "1",
      "no ad network configured in this environment",
    );

    const author = await registerViaApi(api, "e2e_ads");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const title = unique("ad slot");
    // A tagged story, because the tags are what the frame URL must carry. The catalogue is seeded
    // with 116 tags, so this is available on any stack the suite runs against.
    const tags: { id: number }[] = await (await api.get("/api/v1/tags")).json();
    const tagIds = tags.slice(0, 2).map((tag) => tag.id);
    const { story } = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      title,
      undefined,
      tagIds,
    );

    // The slug-less form is the documented 308 into the canonical URL; the slot must survive it.
    await page.goto(`/story/${story.id}`);

    // Provider-agnostic on purpose: the slot carries whichever network the environment names, so
    // the assertion is on the *shape* (one frame, absolute HTTPS, the slot's geometry) rather than
    // on one vendor's URL. That is what makes swapping networks a config change.
    // Scoped to the sidebar: the story page carries the rail plus the footer band and **nothing in
    // between** (the mid unit was removed 2026-12-07 — three stacked 300×250s read as a wall and cost
    // the reader's attention). `:visible` because a Next prefetch can attach a second, hidden copy of
    // the page while the assertion runs — the class ADR-122 recorded.
    const frame = page.locator(
      'aside[data-ad-placement="story_sidebar"] iframe:visible',
    );
    // Exactly one: a second mount of the page must not buy a second impression.
    await expect(frame).toHaveCount(1);
    await expect(frame).toHaveAttribute("src", /^https:\/\//);
    // The rail asks for the vendor's 300×500 skyscraper on a wide viewport and gets it — never a
    // 300×600 squeezed to fit, and never a wider creative scaled down (ADR-133/135).
    await expect(frame).toHaveAttribute("width", "300");
    await expect(frame).toHaveAttribute("height", "500");

    // The auction is told what the page is about. Without `tags` the network has to guess, and the
    // guess is worth less than the tag the story already carries (ADR-133).
    await expect(frame).toHaveAttribute("src", /[?&]tags=[a-z0-9-]/);

    // The frame must not be sandboxed: ads need scripts and cookies inside their own document, and
    // a sandbox that looked safer would render an empty box that nobody notices.
    await expect(frame).not.toHaveAttribute("sandbox", /.*/);

    // Our referrer policy stays ours: the network learns the origin, not the story slug.
    await expect(frame).not.toHaveAttribute("referrerpolicy", /.*/);

    // Exactly two placements on the story page: the rail and the footer band. The mid unit is gone,
    // so a wall of three stacked 300×250s cannot come back by accident.
    await expect(
      page.locator('aside[data-ad-placement="story_sidebar"]'),
    ).toHaveCount(1);
    await expect(page.locator('aside[data-ad-placement="footer"]')).toHaveCount(
      1,
    );
    await expect(
      page.locator('aside[data-ad-placement="between_chapters"]'),
    ).toHaveCount(0);

    // Each surface carries only its own placements. Home shows its hero band and the footer band,
    // and must not leak the story rail (ADR-133/135).
    await page.goto("/");
    await expect(
      page.locator('aside[data-ad-placement="home_hero"]'),
    ).toHaveCount(1);
    await expect(page.locator('aside[data-ad-placement="footer"]')).toHaveCount(
      1,
    );
    await expect(
      page.locator('aside[data-ad-placement="story_sidebar"]'),
    ).toHaveCount(0);
  });

  /**
   * Surfaces that may never be advertised to at all (ADR-133).
   *
   * The page-level rule is an allowlist — only home, the list surfaces, the story page and the
   * chapter reader render a slot — and this spec walks the other side of it. A slot that leaked onto
   * `/wallet` would be advertising beside a payment screen, which is the one place a reader must not
   * be sold to.
   */
  test("a private or transactional page renders no ad slot at all", async ({
    page,
  }) => {
    /**
     * Asserted against the **server HTML**, not a rendered page: the slot's wrapper (`aside` with
     * `data-ad-placement`) is server-rendered, while its frame is mounted by the client. Reading the
     * HTML therefore answers the question directly, and it does not care that `/wallet` and
     * `/subscription` answer a client redirect to `/login` for a signed-out visitor.
     */
    for (const path of [
      "/login",
      "/register",
      "/forgot-password",
      "/wallet",
      "/subscription",
    ]) {
      const response = await page.request.get(path);
      expect(response.status(), path).toBeLessThan(400);
      expect(await response.text(), path).not.toContain("data-ad-placement");
    }
  });

  /**
   * The reader: one unit inside the prose, one between the chapter and the navigation.
   *
   * Two assertions that matter more than the shape of the markup: the in-article unit is the **fourth
   * block** of the article (three paragraphs, then the ad), and the prev/next links are still there
   * and reachable — an ad that covers the way a reader leaves a chapter costs more than it earns.
   */
  test("the reader puts one unit in the prose and one before the chapter navigation", async ({
    page,
    api,
  }) => {
    test.skip(
      (process.env.AD_NETWORK ?? "") !== "1",
      "no ad network configured in this environment",
    );

    const author = await registerViaApi(api, "e2e_ads_reader");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const title = unique("ad reader");
    // Twelve paragraphs, so the unit is eligible (the rule is ten or more).
    const body = Array.from(
      { length: 12 },
      (_unused, index) =>
        `Paragraph ${index + 1} of a chapter long enough to carry a unit.`,
    ).join("\n\n");
    const { story } = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      title,
      body,
    );

    // The reader route needs the cosmetic slug; a stale one is a permanent redirect.
    const slug = title
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "");
    await page.goto(`/story/${story.id}/${slug}/1`);

    const article = page.locator("#reader-article:visible");
    await expect(article).toBeVisible();

    // Three paragraphs, then the ad, then the rest. Read in DOM order, not by CSS position.
    const blocks = await article.locator("> *").evaluateAll((nodes) =>
      nodes.map((node) => {
        const placement =
          node.getAttribute("data-ad-placement") ??
          node
            .querySelector("[data-ad-placement]")
            ?.getAttribute("data-ad-placement");
        return placement ? `ad:${placement}` : node.tagName;
      }),
    );
    expect(blocks.slice(0, 4)).toEqual(["P", "P", "P", "ad:reader_inarticle"]);
    expect(
      blocks.filter((part) => part === "ad:reader_inarticle"),
    ).toHaveLength(1);

    // The chapter-end band, and the navigation still reachable below it.
    await expect(
      page.locator('aside[data-ad-placement="reader_end"]:visible'),
    ).toHaveCount(1);
    await expect(
      page.getByRole("navigation", { name: "Chapters" }),
    ).toBeVisible();

    // Never more than three frames on one page, and every one of them a real request.
    const frames = page.locator("aside[data-ad-network] iframe:visible");
    const count = await frames.count();
    expect(count).toBeLessThanOrEqual(3);
    for (let index = 0; index < count; index += 1) {
      await expect(frames.nth(index)).toHaveAttribute("src", /^https:\/\//);
    }
  });

  /**
   * The bottom band: opt-in, dismissible, and gone for the rest of the session.
   *
   * Skipped unless `NEXT_PUBLIC_AD_STICKY=1`, because the band is deliberately off by default. The
   * two properties asserted here are the ones a reader can feel: it is on a phone, and the close
   * button actually closes it — and keeps it closed when the next chapter loads.
   */
  test("the mobile band closes and stays closed for the session", async ({
    page,
    api,
  }) => {
    test.skip(
      (process.env.AD_NETWORK ?? "") !== "1" ||
        (process.env.NEXT_PUBLIC_AD_STICKY ?? "") !== "1",
      "the bottom band is not enabled in this environment",
    );

    await page.setViewportSize({ width: 390, height: 844 });
    const author = await registerViaApi(api, "e2e_ads_band");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const title = unique("ad band");
    const { story } = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      title,
    );
    const slug = title
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "");
    const reader = `/story/${story.id}/${slug}/1`;

    await page.goto(reader);
    const band = page.locator('[data-ad-band="sticky"]');
    await expect(band).toBeVisible();
    // The creative is the 300×50 mobile banner, never a stretched 320×50.
    await expect(band.locator("iframe")).toHaveAttribute("width", "300");
    await expect(band.locator("iframe")).toHaveAttribute("height", "50");

    // Above the tab bar, not behind it (ADR-135): the band's bottom edge clears the ~44 px the
    // navigation reserves at the foot of the screen.
    const bandBox = await band.boundingBox();
    expect(bandBox).not.toBeNull();
    expect(
      bandBox!.y + bandBox!.height,
      "the band must sit above the mobile tab bar, not under it",
    ).toBeLessThanOrEqual(844 - 44 + 1);

    await band.getByRole("button", { name: "Dismiss advertisement" }).click();
    await expect(band).toHaveCount(0);

    await page.reload();
    await expect(page.locator('[data-ad-band="sticky"]')).toHaveCount(0);
  });

  /**
   * A zone is inventory: one page may mount it once (ADR-142).
   *
   * Two slots of one page that fall back to the same zone serve the same creative twice and report
   * two impressions for one reader — measured on `/` at 900 px and 390 px before the claim existed,
   * where `home_hero` and the `footer` band both landed on the same width tier. The spec walks the
   * viewports where that fallback was observed, plus a story page at 390 px (rail and footer band
   * sharing one phone zone), and asserts that no zone id appears in two frames on a page and that a
   * slot which lost its zone keeps its box and mounts nothing.
   */
  test("a page never mounts the same zone twice", async ({ page, api }) => {
    test.skip(
      (process.env.AD_NETWORK ?? "") !== "1",
      "no ad network configured in this environment",
    );

    const slots: { location: string; src: string }[] = await (
      await api.get("/api/v1/ads/slots")
    ).json();
    // Without a zone on a home-page placement there is nothing to compare; the other specs cover
    // the unconfigured state.
    const homeConfigured = slots.some(
      (slot) => slot.location === "home_hero" || slot.location === "footer",
    );
    test.skip(
      !homeConfigured,
      "no network zone is configured for a home-page placement",
    );

    const zoneIds = () =>
      page.locator("aside[data-ad-network] iframe").evaluateAll((frames) =>
        frames.map((frame) => {
          const src = frame.getAttribute("src") ?? "";
          const match = /[?&]idzone=(\d+)/.exec(src);
          return match ? match[1] : src;
        }),
      );

    for (const [width, height] of [
      [1366, 900],
      [900, 900],
      [390, 844],
    ] as const) {
      await page.setViewportSize({ width, height });
      await page.goto("/");
      // Lazy mounting waits for the slot to come near the viewport.
      await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
      await page.waitForTimeout(500);

      const zones = await zoneIds();
      expect(
        zones.length,
        `no frame at all on / at ${width}px`,
      ).toBeGreaterThan(0);
      expect(
        new Set(zones).size,
        `the same zone is mounted twice on / at ${width}px: ${zones.join(", ")}`,
      ).toBe(zones.length);

      // A slot that lost its zone mounts nothing, keeps a reserved box (no layout shift), and says
      // why it is empty.
      const skipped = page.locator('[data-ad-skipped="duplicate-zone"]');
      for (let index = 0; index < (await skipped.count()); index += 1) {
        const slot = skipped.nth(index);
        await expect(slot.locator("iframe")).toHaveCount(0);
        const box = await slot.locator("div").first().boundingBox();
        expect(box, "a skipped slot must keep its reserved box").not.toBeNull();
        expect(box!.height).toBeGreaterThan(0);
      }
    }

    // The story page at phone size is the other observed fallback: the rail and the footer band
    // both take the phone zone when the story has no wider problem — only one of them may mount it.
    const author = await registerViaApi(api, "e2e_ads_dupe");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const { story } = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      unique("ad dupe"),
    );
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(`/story/${story.id}`);
    await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
    await page.waitForTimeout(500);
    const storyZones = await zoneIds();
    expect(
      new Set(storyZones).size,
      `the same zone is mounted twice on the story page: ${storyZones.join(", ")}`,
    ).toBe(storyZones.length);
  });

  /**
   * The distortion rule, at the viewports the brief names (ADR-133).
   *
   * A banner scaled down by `max-width: 100%` is not a smaller banner, it is a broken one: the vendor
   * drew the creative for the size it was asked for. So every mounted frame must be **at least** as
   * wide as the `width` it declared — if it cannot be, the slot must have chosen the narrow box or
   * nothing at all.
   */
  test("no ad frame is ever scaled below the size it asked for", async ({
    page,
  }) => {
    test.skip(
      (process.env.AD_NETWORK ?? "") !== "1",
      "no ad network configured in this environment",
    );

    for (const [width, height] of [
      [1440, 900],
      [1280, 800],
      [1024, 768],
      [810, 1080],
      [390, 844],
    ]) {
      await page.setViewportSize({ width, height });
      for (const path of ["/", "/stories"]) {
        await page.goto(path);
        // Lazy mounting waits for the slot to come near the viewport.
        await page.evaluate(() =>
          window.scrollTo(0, document.body.scrollHeight),
        );
        await page.waitForTimeout(400);

        const frames = page.locator("aside[data-ad-network] iframe");
        const count = await frames.count();
        for (let index = 0; index < count; index += 1) {
          const frame = frames.nth(index);
          const declared = Number(await frame.getAttribute("width"));
          const actual = await frame.evaluate(
            (element) => element.getBoundingClientRect().width,
          );
          expect(
            actual,
            `${path} at ${width}px: a ${declared}px frame`,
          ).toBeGreaterThanOrEqual(declared - 0.5);
        }
      }
    }
  });
});
