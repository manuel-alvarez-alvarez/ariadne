import { readdirSync, readFileSync } from "node:fs"
import { join } from "node:path"
import { expect, it } from "vitest"

/** The files that draw a heading of their own, with the reason in the name of the test. */
const OWN_HEADING = ["components/panel-header.tsx", "components/section-title.tsx"]

it("draws every section title of a screen, a pane and a dialog with SectionTitle", () => {
  const root = join(process.cwd(), "src")
  const own = readdirSync(root, { recursive: true, encoding: "utf8" })
    .filter((path) => path.endsWith(".tsx") && !path.endsWith(".test.tsx"))
    .filter((path) => /<h[2-6][\s>]/.test(readFileSync(join(root, path), "utf8")))
  expect(own.filter((path) => !OWN_HEADING.includes(path))).toEqual([])
})
