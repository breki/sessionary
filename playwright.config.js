import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./e2e/tests",
  timeout: 30000,
  use: { browserName: "chromium", viewport: { width: 1280, height: 900 } },
  reporter: "list",
});
