import { playwright } from "@vitest/browser-playwright"
import { defineConfig } from "vitest/config"
import type { BrowserCommandContext } from "vitest/node"

import app from "./vite.config.ts"

/** Turn a point in CSS pixels of the test's frame into a point of the page. */
async function frameArea(context: BrowserCommandContext) {
  const tests = await context.frame()
  const area = await (await tests.frameElement()).boundingBox()
  if (!area) throw new Error("the test frame has no box")
  // The frame can be drawn at a scale: its own width is in its CSS pixels.
  const scale = area.width / Number(await tests.evaluate("innerWidth"))
  return (point: { x: number; y: number }) => ({
    x: area.x + point.x * scale,
    y: area.y + point.y * scale,
  })
}

// The browser tests: what jsdom cannot lay out, such as the transcript's
// scroll place, proven in real Chromium and real WebKit (the engine of the
// macOS webview). `npm run test:browser` runs them; `npm test` does not.
export default defineConfig({
  plugins: app.plugins,
  resolve: app.resolve,
  // Bundle the editor's packages in one pass: one that the server finds during
  // a run gets a second copy of `@codemirror/state`, which the editor refuses.
  optimizeDeps: {
    include: [
      "@codemirror/autocomplete",
      "@codemirror/lang-markdown",
      "@codemirror/language",
      "@codemirror/lint",
      "@codemirror/state",
      "@codemirror/theme-one-dark",
      "@codemirror/view",
      "lucide-react/dynamicIconImports",
    ],
  },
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
          const at = await frameArea(context)
          for (const step of steps) {
            const { x, y } = at(step)
            if (step.type === "move") await page.mouse.move(x, y, { steps: 4 })
            else if (step.type === "down") await page.mouse.down()
            else await page.mouse.up()
          }
        },
        // Real touch input, in Chromium alone: the browser scrolls natively
        // under a moving touch (`touch` in `src/test/browser-console.tsx`).
        async touch(context, steps: { type: "start" | "move" | "end"; x: number; y: number }[]) {
          const browser = context.page.context().browser()?.browserType().name()
          if (browser !== "chromium") throw new Error("touch needs Chromium")
          const at = await frameArea(context)
          const cdp = await context.page.context().newCDPSession(context.page)
          for (const step of steps) {
            const type =
              step.type === "start" ? "touchStart" : step.type === "move" ? "touchMove" : "touchEnd"
            const touchPoints = step.type === "end" ? [] : [at(step)]
            await cdp.send("Input.dispatchTouchEvent", { type, touchPoints })
          }
          await cdp.detach()
        },
      },
    },
  },
})
