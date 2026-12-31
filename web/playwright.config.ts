import { defineConfig } from "@playwright/test";

/** The real server, which needs `cargo build` and `npm run build`. */
const PORT = 8181;
export const STATE = new URL("test-results/state", import.meta.url).pathname;
export const PROGRAM = new URL("../target/debug/midiweaver", import.meta.url).pathname;

export default defineConfig({
  testDir: "tests/e2e",
  outputDir: "test-results/pages",
  forbidOnly: true,
  reporter: "list",
  use: {
    baseURL: `http://localhost:${PORT}`,
    locale: "en-GB",
    viewport: { width: 1440, height: 900 },
    // Another browser than the one that Playwright installs.
    launchOptions: { executablePath: process.env.CHROMIUM },
  },
  webServer: {
    command: `${PROGRAM} web tests/demo --port ${PORT} --page dist`,
    env: { XDG_STATE_HOME: STATE, XDG_RUNTIME_DIR: STATE },
    port: PORT,
  },
});
