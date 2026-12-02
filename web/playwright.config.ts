import type { PlaywrightTestConfig } from "@playwright/test";
import { devices } from "@playwright/test";

/**
 * A smoke test of the dashboard in a real browser: ``npm run test:e2e``
 * (once, ``npx playwright install chromium`` first).
 *
 * It starts Vite's dev server on :8888, as ``npm run dev`` does (or, away
 * from CI, uses one already running there), and the test answers every
 * API call itself in the browser (see e2e/), so no collector is needed.
 * The dev server it starts has its proxy pointed at a port nothing
 * listens on, so a call the test forgot to answer fails rather than
 * reaching a collector running on this machine.
 *
 * See https://playwright.dev/docs/test-configuration.
 */
const config: PlaywrightTestConfig = {
  testDir: "./e2e",
  /* Maximum time one test can run for. */
  timeout: 30 * 1000,
  expect: {
    /* Maximum time expect() waits for the condition to be met. */
    timeout: 5000,
  },
  /* Fail the build on CI if you accidentally left test.only in the source code. */
  forbidOnly: !!process.env.CI,
  /* Retry on CI only */
  retries: process.env.CI ? 2 : 0,
  /* Opt out of parallel tests on CI. */
  workers: process.env.CI ? 1 : undefined,
  /* Reporter to use. See https://playwright.dev/docs/test-reporters */
  reporter: "list",
  use: {
    /* Maximum time each action such as `click()` can take. Defaults to 0 (no limit). */
    actionTimeout: 0,
    /* The dev server's address (vite.config.ts). */
    baseURL: "http://localhost:8888",
    /* Collect trace when retrying the failed test. See https://playwright.dev/docs/trace-viewer */
    trace: "on-first-retry",
  },

  projects: [
    {
      name: "chromium",
      use: {
        ...devices["Desktop Chrome"],
      },
    },
  ],

  webServer: {
    command: "npx vite --port 8888 --strictPort",
    url: "http://localhost:8888",
    reuseExistingServer: !process.env.CI,
    env: {
      // Discard: nothing answers there.
      VIGIL_COLLECTOR_URL: "http://127.0.0.1:9",
    },
  },
};

export default config;
