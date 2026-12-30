import { expect, it } from "vitest"

import { originalsOf } from "./pairs"

const PR = "https://github.com/acme/app/pull/1"
const row = (key: string, host: string, operation?: "review") => ({
  key,
  host,
  task: { pr_url: PR, operation },
})

it("takes the original task that the row's own host lists, else the first of the request", () => {
  const original = (...rows: ReturnType<typeof row>[]) => originalsOf(rows).get("review")?.key

  expect(original(row("far", "box"), row("near", "local"), row("review", "local", "review"))).toBe(
    "near",
  )
  expect(original(row("first", "box"), row("next", "box"), row("review", "local", "review"))).toBe(
    "first",
  )
})

it("pairs no row without a pull request", () => {
  const none = { key: "task", host: "local", task: { pr_url: null } }
  const review = {
    key: "review",
    host: "local",
    task: { pr_url: null, operation: "review" as const },
  }

  expect([...originalsOf([none, review])]).toEqual([])
})
