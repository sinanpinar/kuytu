import type { APIRequestContext } from "@playwright/test";

import { cardByTitle, expect, registerViaApi, signIn, test } from "../support";

/** Credit the mock wallet so the plan can be bought (the container enables the mock provider). */
async function creditCoins(
  api: APIRequestContext,
  token: string,
  coins: number,
): Promise<void> {
  const response = await api.post("/api/v1/wallet/purchase", {
    headers: { Authorization: `Bearer ${token}` },
    data: {
      coins,
      idempotency_key: `e2e_${Math.random().toString(36).slice(2, 12)}`,
    },
  });
  expect(response.ok(), await response.text()).toBeTruthy();
}

test.describe("subscriptions", () => {
  test("plans are coin-priced and a short balance points at the coin page", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_sub_ui");
    await signIn(page, account.email);
    await page.goto("/subscription");

    await expect(
      page.getByRole("heading", { name: "Monthly", exact: true }),
    ).toBeVisible();
    await expect(
      page.getByRole("heading", { name: "3 Months", exact: true }),
    ).toBeVisible();
    await expect(
      page.getByRole("heading", { name: "Yearly", exact: true }),
    ).toBeVisible();
    await expect(
      page.getByText("250 coins", { exact: true }).first(),
    ).toBeVisible();

    // A zero balance cannot buy anything; the card offers the coin purchase page instead.
    await expect(
      page.getByText("You do not have enough coins for this plan.").first(),
    ).toBeVisible();
    await expect(
      page.getByRole("link", { name: "Buy coins", exact: true }).first(),
    ).toBeVisible();
  });

  test("a reader buys a plan with coins and sees the running period", async ({
    page,
    api,
  }) => {
    const account = await registerViaApi(api, "e2e_sub_buy");
    await creditCoins(api, account.token, 300);
    await signIn(page, account.email);
    await page.goto("/subscription");

    const monthly = page.locator("li", { hasText: "Monthly" }).first();
    await monthly
      .getByRole("button", { name: "Subscribe with coins", exact: true })
      .click();
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Subscribe with coins", exact: true })
      .click();

    await expect(page.getByText("Your subscription is active.")).toBeVisible();
    await expect(page.getByText("Active", { exact: true })).toBeVisible();
    await expect(
      page.getByText("Monthly", { exact: true }).first(),
    ).toBeVisible();
    // 300 credited - 250 for the monthly plan. Scoped to the Balance card: the plan list renders
    // coin prices too, and one of them can read the same string (found by a full run, 2026-11-15).
    await expect(
      cardByTitle(page, "Balance").getByText("50 coins", { exact: true }),
    ).toBeVisible();
  });
});
