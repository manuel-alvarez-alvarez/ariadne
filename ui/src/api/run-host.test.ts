import { expect, it } from "vitest"

import { resolveRunHost, UNKNOWN_HOST } from "./run-host"

const OWNERS = new Map([
  ["mac-id", "local"],
  ["malvarez-id", "malvarez"],
])

it("names the configured host that holds the daemon id of a row", () => {
  expect(resolveRunHost(OWNERS, "mac-id")).toBe("local")
  expect(resolveRunHost(OWNERS, "malvarez-id")).toBe("malvarez")
})

it("labels a row whose daemon id no configured host holds as an unknown host", () => {
  expect(resolveRunHost(OWNERS, "stranger-id")).toBe("unknown host")
  expect(resolveRunHost(OWNERS, undefined)).toBe(UNKNOWN_HOST)
  expect(resolveRunHost(OWNERS, null)).toBe(UNKNOWN_HOST)
})
