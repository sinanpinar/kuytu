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

test.describe("reading a published story", () => {
  test("a signed-out visitor reads a chapter without seeing private chrome", async ({
    page,
    api,
  }) => {
    const author = await registerViaApi(api, "e2e_reader_author");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const title = unique("e2e_public_story");
    const prose = `A first chapter written by ${author.username}.`;
    const { story } = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      title,
      prose,
    );

    await page.goto(`/story/${story.id}/${slugify(title)}`);
    await page.waitForLoadState("networkidle");
    await expect(
      page.getByRole("heading", { name: title, level: 1 }),
    ).toBeVisible();
    await expect(page.getByRole("heading", { name: "Chapters" })).toBeVisible();

    // The chapter row links to the reader; the prose is rendered there.
    await page
      .getByRole("link", { name: new RegExp(`${title} — chapter 1`) })
      .click();
    await page.waitForLoadState("networkidle");
    await expect(page.getByText(prose).first()).toBeVisible();
    // Commenting requires an account; a visitor is invited to sign in instead.
    await expect(page.getByText("Sign in to comment")).toBeVisible();
  });

  test("a reader can like the story and post a comment", async ({
    page,
    api,
  }) => {
    const author = await registerViaApi(api, "e2e_reader_author2");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const reader = await registerViaApi(api, "e2e_reader_client");
    const title = unique("e2e_comment_story");
    const { story } = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      title,
    );

    await signIn(page, reader.email);
    await page.goto(`/story/${story.id}/${slugify(title)}`);

    const likeButton = page.getByRole("button", { name: /^Like\b/ });
    await likeButton.click();
    await expect(
      page.getByRole("button", { name: /^Liked\b/ }),
    ).toHaveAttribute("aria-pressed", "true");

    await page
      .getByRole("link", { name: new RegExp(`${title} — chapter 1`) })
      .click();
    const comment = unique("e2e_comment_text");
    await page.getByLabel("Write a comment").fill(comment);
    await page.getByRole("button", { name: "Post comment" }).click();
    await expect(page.getByText(comment)).toBeVisible();
    // The thread names its reader (ADR-138): the row links to the profile instead of printing an id.
    await expect(page.getByRole("link", { name: reader.username })).toBeVisible();

    // The comment is stored, so a reload (fresh server render) still shows it.
    await page.reload();
    await expect(page.getByText(comment)).toBeVisible();

    // Deleting is destructive, so it asks first and a cancel keeps the comment (ADR-138).
    await page.getByRole("button", { name: "Delete" }).click();
    const confirm = page.getByRole("alertdialog");
    await expect(confirm.getByText("Delete this comment?")).toBeVisible();
    await confirm.getByRole("button", { name: "Cancel" }).click();
    await expect(confirm).toBeHidden();
    await expect(page.getByText(comment)).toBeVisible();

    await page.getByRole("button", { name: "Delete" }).click();
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Delete" })
      .click();
    await expect(page.getByText(comment)).toBeHidden();
  });

  test("like, favorite and follow survive a reload", async ({ page, api }) => {
    // The suite shares one client IP, and registration is limited to 3/min: the setup can wait
    // out one limiter window, so this test needs more than the default budget.
    test.setTimeout(180_000);
    const author = await registerViaApi(api, "e2e_persist_author");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const reader = await registerViaApi(api, "e2e_persist_client");
    const title = unique("e2e_persist_story");
    const { story } = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      title,
    );

    await signIn(page, reader.email);
    await page.goto(`/story/${story.id}/${slugify(title)}`);
    await page.waitForLoadState("networkidle");

    // The accessible name is "<label> <count>"; `\b` keeps "Like" from matching "Liked".
    const like = page.getByRole("button", { name: /^Like\b/ });
    const favorite = page.getByRole("button", { name: /^Favorite\b/ });
    const follow = page.getByRole("button", { name: /^Follow\b/ });

    // Counters are rendered on the server, so they exist before any click.
    await expect(like).toHaveText(/\d/);
    await expect(follow).toHaveText(/\d/);

    await like.click();
    await expect(
      page.getByRole("button", { name: /^Liked\b/ }),
    ).toHaveAttribute("aria-pressed", "true");
    await favorite.click();
    await expect(
      page.getByRole("button", { name: /^Favorited\b/ }),
    ).toHaveAttribute("aria-pressed", "true");
    await follow.click();
    await expect(
      page.getByRole("button", { name: /^Following\b/ }),
    ).toHaveAttribute("aria-pressed", "true");

    // The state comes from the read endpoint, so a fresh server render keeps it.
    await page.reload();
    await page.waitForLoadState("networkidle");
    const liked = page.getByRole("button", { name: /^Liked\b/ });
    await expect(liked).toHaveAttribute("aria-pressed", "true");
    await expect(
      page.getByRole("button", { name: /^Favorited\b/ }),
    ).toHaveAttribute("aria-pressed", "true");
    await expect(
      page.getByRole("button", { name: /^Following\b/ }),
    ).toHaveAttribute("aria-pressed", "true");
    // A counter is still there — it never drops to nothing after a reload.
    await expect(liked).toHaveText(/\d/);

    // Toggling off is equally durable.
    await liked.click();
    await expect(page.getByRole("button", { name: /^Like\b/ })).toHaveAttribute(
      "aria-pressed",
      "false",
    );
    await page.reload();
    await page.waitForLoadState("networkidle");
    await expect(page.getByRole("button", { name: /^Like\b/ })).toHaveAttribute(
      "aria-pressed",
      "false",
    );
    await expect(
      page.getByRole("button", { name: /^Favorited\b/ }),
    ).toHaveAttribute("aria-pressed", "true");
  });

  test("the story page lists its tags as links to the tag feed", async ({
    page,
    api,
  }) => {
    test.setTimeout(180_000);
    const author = await registerViaApi(api, "e2e_tags_author");
    const admin = await loginViaApi(api, ADMIN_EMAIL, ADMIN_PASSWORD);
    const tags = await (await api.get("/api/v1/tags?limit=1")).json();
    expect(
      tags.length,
      "the taxonomy seed must contain at least one tag",
    ).toBeGreaterThan(0);
    const tag = tags[0];

    const title = unique("e2e_tags_story");
    const { story } = await publishStoryViaApi(
      api,
      author.token,
      admin.access_token,
      title,
      "A tagged chapter.",
      [tag.id],
    );

    await page.goto(`/story/${story.id}/${slugify(title)}`);
    await page.waitForLoadState("networkidle");

    await expect(page.getByText("Tags:")).toBeVisible();
    const tagLink = page.getByRole("link", { name: tag.name, exact: true });
    await expect(tagLink).toHaveAttribute("href", `/tag/${tag.slug}`);

    // The chip actually leads to the tag feed, which lists the story.
    await tagLink.click();
    await expect(page).toHaveURL(new RegExp(`/tag/${tag.slug}$`));
    // The card title is a link (CardTitle renders a div, not a heading).
    await expect(page.getByRole("link", { name: title }).first()).toBeVisible();
  });

  test("an unknown story renders the not-found page", async ({ page }) => {
    await page.goto("/story/999999999/unknown-title");
    await expect(
      page.getByRole("heading", { name: "This page does not exist" }),
    ).toBeVisible();
  });
});
