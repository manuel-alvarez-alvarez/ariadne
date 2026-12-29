// Measure the desktop UI in a real browser against the daemon of sandbox.sh.
//
//   node browser_bench.mjs connections HOME_DIR UI_DIR [webkit|chromium]
//   node browser_bench.mjs app         HOME_DIR UI_DIR [webkit|chromium]
//
// UI_DIR is `ui/`, with its packages installed. The built app comes from
// UI_DIST (default UI_DIR/dist). A loopback proxy serves the app and passes
// every other path to HOME_DIR/ariadne.sock, so the browser never talks to a
// daemon outside the sandbox: a request to any other address is refused.
import fs from "node:fs"
import http from "node:http"
import { createRequire } from "node:module"
import path from "node:path"

const [mode, home, ui, engine = "webkit"] = process.argv.slice(2)
const socketPath = path.join(path.resolve(home), "ariadne.sock")
if (!fs.existsSync(path.join(home, ".performance-review"))) throw new Error(`refusing ${home}: make_home.py did not make it`)
const dist = path.resolve(process.env.UI_DIST ?? path.join(ui, "dist"))
const playwright = createRequire(path.resolve(ui, "package.json"))("playwright")
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml" }

const server = http.createServer((request, response) => {
  const url = new URL(request.url, "http://x")
  if (url.pathname === "/stub") {
    // One answer after `ms`, for the connection test alone.
    setTimeout(() => response.end("ok"), Number(url.searchParams.get("ms") ?? 0))
    return
  }
  if (url.pathname === "/blank") return response.setHeader("content-type", "text/html").end("<p>blank")
  if (/^\/(v1|otlp|api|loki)\//.test(url.pathname)) {
    const headers = { ...request.headers, host: "localhost" }
    delete headers.origin
    const upstream = http.request(
      { socketPath, path: request.url, method: request.method, headers },
      (answer) => {
        response.writeHead(answer.statusCode, answer.headers)
        answer.pipe(response)
      },
    )
    upstream.on("error", () => response.destroy())
    response.on("close", () => upstream.destroy())
    request.pipe(upstream)
    return
  }
  let file = path.join(dist, path.normalize(url.pathname))
  if (!file.startsWith(dist) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) file = path.join(dist, "index.html")
  response.setHeader("content-type", TYPES[path.extname(file)] ?? "application/octet-stream")
  fs.createReadStream(file).pipe(response)
})
await new Promise((ready) => server.listen(0, "127.0.0.1", ready))
const base = `http://127.0.0.1:${server.address().port}`
const browser = await playwright[engine].launch()
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
await context.route((url) => url.origin !== base, (route) => route.abort())
const page = await context.newPage()
const round = (value) => Math.round(value)

async function connections() {
  await page.goto(`${base}/blank`)
  // `streams` open event streams and `slow` slow reads, then one fast read.
  const fast = (streams, slow, slowPath) =>
    page.evaluate(
      async ([streams, slow, slowPath]) => {
        const sources = Array.from({ length: streams }, () => new EventSource("/v1/events/stream"))
        await Promise.all(sources.map((s) => new Promise((open) => s.addEventListener("open", open))))
        const reads = Array.from({ length: slow }, (_, i) =>
          fetch(`${slowPath}${slowPath.includes("?") ? "&" : "?"}n=${i}`).then((r) => r.text()),
        )
        await new Promise((r) => setTimeout(r, 100))
        const began = performance.now()
        await fetch("/v1/version").then((r) => r.text())
        const took = performance.now() - began
        await Promise.all(reads)
        for (const source of sources) source.close()
        return took
      },
      [streams, slow, slowPath],
    )
  for (const [streams, slow] of [[0, 0], [0, 5], [0, 6], [1, 4], [1, 5], [2, 4], [3, 3]])
    console.log(`${engine} streams=${streams} slow(2 s)=${slow}: fast read ${round(await fast(streams, slow, "/stub?ms=2000"))} ms`)
  for (const slow of [1, 5]) console.log(`${engine} streams=1 /v1/tasks=${slow}: fast read ${round(await fast(1, slow, "/v1/tasks"))} ms`)
}

async function app() {
  const calls = []
  page.on("requestfinished", async (request) => {
    const url = new URL(request.url())
    if (!url.pathname.startsWith("/v1/")) return
    const timing = request.timing()
    const sizes = await request.sizes().catch(() => ({ responseBodySize: 0 }))
    calls.push({ at: Date.now(), path: request.method() + " " + url.pathname, ms: timing.responseEnd, bytes: sizes.responseBodySize })
  })
  const summary = (title, since) => {
    const rows = {}
    for (const call of calls.filter((c) => c.at >= since)) {
      const row = (rows[call.path.replace(/01[0-9a-z]{24}/g, "{id}")] ??= { n: 0, ms: 0, kb: 0 })
      row.n += 1
      row.ms = Math.max(row.ms, round(call.ms))
      row.kb += round(call.bytes / 1000)
    }
    console.log(title)
    for (const [name, row] of Object.entries(rows).sort((a, b) => b[1].ms - a[1].ms).slice(0, 9))
      console.log(`  ${String(row.n).padStart(3)} x ${name}: slowest ${row.ms} ms, ${row.kb} kB on the wire`)
  }
  await page.addInitScript((baseUrl) => {
    if (!localStorage.getItem("ariadne.settings"))
      localStorage.setItem("ariadne.settings", JSON.stringify({ state: { baseUrl, goalStatusFilter: "" }, version: 0 }))
    // The longest stall of the main thread, from a timer that asks for 10 ms.
    window.stalls = []
    let last = performance.now()
    setInterval(() => {
      const now = performance.now()
      if (now - last > 60) window.stalls.push(Math.round(now - last))
      last = now
    }, 10)
  }, base)
  const stalls = () => page.evaluate(() => window.stalls.splice(0).sort((a, b) => b - a).slice(0, 5))
  const quiet = async (ms) => {
    let last = -1
    while (last !== calls.length) {
      last = calls.length
      await page.waitForTimeout(ms)
    }
  }
  let since = Date.now()
  await page.goto(base)
  await page.waitForFunction(() => document.querySelectorAll("main a, main button").length > 20, null, { timeout: 60000 })
  console.log(`${engine}: board usable after ${Date.now() - since} ms`)
  await quiet(2500)
  summary("reads of the first screen:", since)
  console.log("main thread stalls (ms):", await stalls(), "DOM nodes:", await page.evaluate(() => document.querySelectorAll("*").length))

  const failed = await (await context.request.get(`${base}/v1/tasks?status=failed`)).json()
  if (failed.tasks.length === 0) return console.log("no failed task to edit; see README.md")
  for (const screen of ["/", "/settings", "/skills"]) {
    await page.goto(base + screen)
    await quiet(2500)
    await stalls()
    since = Date.now()
    await context.request.patch(`${base}/v1/tasks/${failed.tasks[0].id}`, { data: { title: `edited ${since}` } })
    await page.waitForTimeout(300)
    await quiet(2000)
    summary(`one task_updated event, screen ${screen}:`, since)
    console.log("  main thread stalls (ms):", await stalls())
  }
}

try {
  await (mode === "connections" ? connections() : app())
} finally {
  await browser.close()
  server.closeAllConnections()
  server.close()
}
