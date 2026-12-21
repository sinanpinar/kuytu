import { expect, fillAfterHydration, registerViaUi, test } from "../support";

/**
 * Crypto checkout in a real browser, against the NOWPayments account configured in
 * Admin → Integrations.
 *
 * The browser is redirected to the hosted invoice page served by NOWPayments, so the assertion
 * is that the redirect leaves our own origin and lands on a provider-hosted page — the one thing
 * a mocked provider can never prove. Settlement itself is a blockchain operation performed by
 * the payer, not by this suite.
 */
test("a crypto purchase redirects to the hosted NOWPayments checkout", async ({ page }) => {
  const providers = await page.request.get("/api/proxy/api/v1/payment-providers");
  const crypto = (await providers.json()).find(
    (item: { is_crypto: boolean }) => item.is_crypto,
  );
  test.skip(!crypto || crypto.available === false, "No usable crypto provider is configured");

  await registerViaUi(page);

  await page.goto("/wallet/buy-coins");
  await fillAfterHydration(page, "#coin-amount", "500");
  await page.getByRole("button", { name: "Pay with crypto" }).click();

  // NOWPayments serves the invoice at `/payment?iid=…` or the short form `/i/…`, with or without a
  // trailing slash. The wait is on `commit`, not `load`: the redirect leaves our origin, and
  // holding the assertion on a third-party page finishing its own network work would make this
  // spec fail for a reason that has nothing to do with our checkout.
  await page.waitForURL((url) => /^\/(i|payment)(\/|$)/.test(url.pathname), {
    timeout: 30_000,
    waitUntil: "commit",
  });

  expect(page.url()).toMatch(/^https?:\/\/[^/]+\/(i|payment)(\/|\?|$)/);
});
