import { defineConfig, devices } from "@playwright/test";

/**
 * Playwright configuration for the Compose stack.
 *
 * The application is already running (the `web` service is healthy before this container
 * starts), so there is no `webServer` block: the suite drives the real production build.
 * Tests share the `e2e_` fixture namespace, so they run one at a time.
 */
const baseURL = process.env.BASE_URL;
if (!baseURL) throw new Error("BASE_URL must be set for the browser suite");

export default defineConfig({
  testDir: "./specs",
  // A subdirectory: Playwright empties its output dir, and the mount point itself cannot be removed.
  outputDir: process.env.PLAYWRIGHT_OUTPUT_DIR ?? "/test-results/playwright",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  // Setup does more than drive the UI: a spec registers accounts and signs in, and the API's
  // rate limiter (3 registers / 5 logins per minute, shared IP) may need one window to pass.
  timeout: 180_000,
  expect: { timeout: 10_000 },
  forbidOnly: true,
  reporter: [["list"]],
  // The e-mail policy is switched off for the run (a browser test cannot read a mailbox) and
  // restored afterwards; see the two files for the exact contract.
  globalSetup: "./global-setup.ts",
  globalTeardown: "./global-teardown.ts",
  use: {
    baseURL,
    locale: "en-US",
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "off",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
});
