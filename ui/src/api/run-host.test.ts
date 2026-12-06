import { expect, it } from "vitest"

import { type RunHostContext, resolveRunHost } from "./run-host"

const CONTEXT: RunHostContext = {
  owners: new Map([
    ["mac-id", "local"],
    ["far-id", "far"],
  ]),
  addresses: new Map([["http://far.test:7676", "far"]]),
  listings: new Map([
    [
      "box",
      new Map([
        ["worker", "http://far.test:7676/"],
        ["elsewhere", "http://else.test:7676"],
      ]),
    ],
  ]),
}

it("names the listing host for a row that runs on its own daemon", () => {
  expect(resolveRunHost(CONTEXT, "box", "local")).toBe("box")
  expect(resolveRunHost(CONTEXT, "local", undefined)).toBe("local")
})

it("names the host a row runs on when local lists it", () => {
  expect(resolveRunHost(CONTEXT, "local", "malvarez")).toBe("malvarez")
})

it("resolves the host a remote daemon names by the address the app calls", () => {
  expect(resolveRunHost(CONTEXT, "box", "worker")).toBe("far")
})

it("resolves work that a remote daemon runs on this machine by its execution owner", () => {
  expect(resolveRunHost(CONTEXT, "box", "mac", "mac-id")).toBe("local")
})

it("takes a name the app cannot resolve for this machine", () => {
  expect(resolveRunHost(CONTEXT, "box", "elsewhere")).toBe("local")
  expect(resolveRunHost(CONTEXT, "box", "unlisted")).toBe("local")
  expect(resolveRunHost(CONTEXT, "box", "mac", "unknown-id")).toBe("local")
})
