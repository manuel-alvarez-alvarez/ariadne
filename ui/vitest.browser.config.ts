import { playwright } from "@vitest/browser-playwright"
import { defineConfig } from "vitest/config"

import app from "./vite.config.ts"

// The browser tests: what jsdom cannot lay out, such as the transcript's
// scroll place, proven in real Chromium and real WebKit (the engine of the
// macOS webview). `npm run test:browser` runs them; `npm test` does not.
export default defineConfig({
  plugins: app.plugins,
  resolve: app.resolve,
  test: {
    include: ["src/**/*.browser.test.{ts,tsx}"],
    setupFiles: ["./src/test/browser-setup.ts"],
    testTimeout: 15_000,
    hookTimeout: 15_000,
    reporters: process.env.CI ? ["default", "junit"] : ["default"],
    outputFile: process.env.CI ? { junit: "./junit-browser.xml" } : undefined,
    browser: {
      enabled: true,
      headless: true,
      provider: playwright(),
      // The size of a session panel on a laptop screen.
      viewport: { width: 640, height: 720 },
      instances: [{ browser: "chromium" }, { browser: "webkit" }],
    },
  },
})
