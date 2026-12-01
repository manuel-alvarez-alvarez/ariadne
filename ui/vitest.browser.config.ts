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
      commands: {
        // Real mouse input, by the driver: a press, a move and a release at
        // points in CSS pixels of the test's frame (`pointer` in
        // `src/test/browser-console.tsx`).
        async pointer(context, steps: { type: "move" | "down" | "up"; x: number; y: number }[]) {
          const { page } = context
          const tests = await context.frame()
          const area = await (await tests.frameElement()).boundingBox()
          if (!area) throw new Error("the test frame has no box")
          // The frame can be drawn at a scale: its own width is in its CSS pixels.
          const width = await tests.evaluate("innerWidth")
          const scale = area.width / Number(width)
          for (const step of steps) {
            const x = area.x + step.x * scale
            const y = area.y + step.y * scale
            if (step.type === "move") await page.mouse.move(x, y, { steps: 4 })
            else if (step.type === "down") await page.mouse.down()
            else await page.mouse.up()
          }
        },
      },
    },
  },
})
