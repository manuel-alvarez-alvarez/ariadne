import { fileURLToPath, URL } from "node:url"

import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { configDefaults, defineConfig, type Plugin } from "vitest/config"

// Vitest puts `node` first in the `client` conditions its jsdom tests resolve
// with. The shipped app runs in a webview, so drop it there.
function browserConditions(): Plugin {
  return {
    name: "ariadne:browser-conditions",
    configEnvironment: {
      order: "post",
      handler(name, config) {
        if (name !== "client" || !process.env.VITEST) return
        config.resolve ??= {}
        config.resolve.conditions = config.resolve.conditions?.filter((c) => c !== "node")
      },
    },
  }
}

// `sonner` injects its stylesheet via a top-level `__insertCSS` helper on each
// module reload. Tag only that `<style>` element with its initial CSS text so
// `setup.ts` can exempt Sonner's sheet from jsdom's CSS cascade without
// exempting custom test stylesheets that happen to mention `[data-sonner-toaster]`.
function tagSonnerStylesheet(): Plugin {
  return {
    name: "ariadne:tag-sonner-stylesheet",
    transform(code, id) {
      if (!process.env.VITEST || !/[\\/]sonner[\\/]dist[\\/]index\.m?js(?:$|\?)/.test(id)) return
      const marker = "function __insertCSS(code) {"
      const anchor = "style.type = 'text/css'"
      if (!code.includes(marker) || !code.includes(anchor)) return
      return code.replace(anchor, `${anchor}; style[Symbol.for("ariadne.test.sonnerStyle")] = code`)
    },
  }
}

// The dev server is what `tauri dev` points its webview at, so the port is
// fixed and failing to get it must be an error rather than a silent fallback.
export default defineConfig({
  plugins: [react(), tailwindcss(), browserConditions(), tagSonnerStylesheet()],
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      // Rust sources are rebuilt by `tauri dev`, not by Vite.
      ignored: ["**/src-tauri/**"],
    },
    // The Dashboards screen's iframe opens `/dashboard/`: in a packaged build that
    // is the `ui/dashboard` package's own build, under this one's `dist/`
    // (see its own `vite.config.ts`); in development it is this package's
    // dev server instead, so the iframe stays same-origin either way.
    proxy: {
      "/dashboard": {
        target: "http://localhost:1421",
        changeOrigin: true,
        ws: true,
      },
    },
  },
  // `tauri dev` sets TAURI_* env vars; expose them alongside VITE_*.
  envPrefix: ["VITE_", "TAURI_"],
  test: {
    // `ui/dashboard` is its own package, with its own vitest config and its
    // own `npm test`; left to its default discovery, this config would also
    // pick up its test files and run them against this package's own
    // dependency tree (React 19, `@tanstack/react-query` v5) instead of that
    // package's own (React 18, v4) — silently, since nothing here excludes
    // a sibling directory by default the way `node_modules` is.
    include: ["src/**/*.test.{ts,tsx}", "scripts/**/*.test.mjs"],
    // The browser tests run in real browsers, under `vitest.browser.config.ts`.
    exclude: [...configDefaults.exclude, "src/**/*.browser.test.{ts,tsx}"],
    // OpenTelemetry picks its browser or Node.js exporter through a
    // `#platform` import. Node.js itself would load the Node.js one, which
    // posts over `http` and misses the stubbed `fetch`; inlined, Vite
    // resolves it with the client conditions `browserConditions` leaves, as
    // the shipped app does.
    // `sonner` keeps its toasts in a module-level store; loaded natively it
    // would hand one file's last toast to the Toaster of the next
    // (`isolate: false` keeps native modules), so it is inlined to be reloaded
    // with the rest of the registry.
    server: { deps: { inline: [/@opentelemetry\//, /\/sonner\//] } },
    // The daemon stub and the jsdom shims have to be in place before a test
    // module — and so `@/api` — is imported. Which environment a file runs in
    // is still the file's own `@vitest-environment` docblock: most of them are
    // pure and have no business paying for a DOM.
    setupFiles: ["./src/test/fresh-modules.ts", "./src/test/setup.ts"],
    // A worker is reused for the next file instead of being started afresh:
    // `react`, `lucide-react` and the DOM libraries are then loaded once per
    // worker, not once per file. `fresh-modules.ts` empties the registry of
    // the app's own modules between files, and `setup.ts` resets what a test
    // leaves on `globalThis`.
    isolate: false,
    // A test or hook that has not settled by then is hung, not slow: it fails
    // and names itself, instead of holding its worker for Vitest's default
    // and then a busy machine's retry. A test runs in well under a second
    // alone; the margin is for a shared machine, not for slow tests.
    testTimeout: 15_000,
    hookTimeout: 15_000,
    // CI turns a failing test into a named annotation (see ci.yml); adding
    // the junit reporter only there keeps a local `npm test` writing nothing
    // extra to disk.
    reporters: process.env.CI ? ["default", "junit"] : ["default"],
    outputFile: process.env.CI ? { junit: "./junit.xml" } : undefined,
    // Capped rather than left at the host's own core count: a worker per
    // core is what turns one slow neighbour process on a shared machine
    // into dozens of starved workers each missing their own test's timeout,
    // not just the one test actually doing the colliding work.
    maxWorkers: 4,
  },
})
