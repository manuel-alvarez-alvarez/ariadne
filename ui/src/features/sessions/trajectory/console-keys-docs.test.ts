/**
 * The `?` overlay of the console, `ui/README.md` and the app's cheat sheet
 * name the same keys (desktop-app, "Key that opens the key overlay").
 */

import { readFileSync } from "node:fs"
import { resolve } from "node:path"

import { expect, it } from "vitest"

import { SHORTCUT_HELP } from "@/hooks/use-global-shortcuts"

import { CONSOLE_KEYS } from "./console-keys"

const README = readFileSync(resolve(__dirname, "../../../../README.md"), "utf8")

/** The rows of the README's table of console keys, in their order. */
function readmeRows(): string[] {
  return README.split("\n").filter((line) => /^\| [A-Z][a-z]+ \| `/.test(line))
}

it("lists in the README each key of the overlay, zone by zone, in its order", () => {
  const rows = CONSOLE_KEYS.flatMap((group) =>
    group.keys.map((key) => `| ${group.zone} | \`${key.keys}\` | ${key.what} |`),
  )
  expect(readmeRows()).toEqual(rows)
})

it("names the console's overlay in the cheat sheet and in the README's chord table", () => {
  const row = SHORTCUT_HELP.find((one) => one.keys === "? in a console")
  expect(row?.what).toBe("The console's keys, by zone")
  expect(README).toContain("| `?` in a console | the console's keys, by zone |")
})

it("lists in the cheat sheet each key of the overlay, zone by zone, in its order", () => {
  const rows = SHORTCUT_HELP.filter((one) => one.zone !== undefined).map((one) => [
    one.zone,
    one.keys,
    one.what,
  ])
  expect(rows).toEqual(
    CONSOLE_KEYS.flatMap((group) => group.keys.map((key) => [group.zone, key.keys, key.what])),
  )
})
