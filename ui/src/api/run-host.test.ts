import { expect, it } from "vitest"

import { runHostOf } from "./run-host"

it("names the listing host for a row that runs on its own daemon", () => {
  expect(runHostOf("box", "local")).toBe("box")
  expect(runHostOf("local", undefined)).toBe("local")
})

it("names the host a row runs on when local lists it", () => {
  expect(runHostOf("local", "malvarez")).toBe("malvarez")
})

it("keeps a row on the named host that lists it, whatever name that daemon gives", () => {
  expect(runHostOf("box", "other")).toBe("box")
})
