import { expect, it } from "vitest"
import { aForge, aRepository } from "@/test/fixtures"
import { resolvePicks } from "./pairing"

const on = (host: string, branch: string) => ({
  ...aRepository({ id: `${host}-${branch}`, base_branch: branch, forge: aForge() }),
  host,
})
const ids = (...args: Parameters<typeof resolvePicks>) => resolvePicks(...args).map((one) => one.id)

it("takes a checkout on another branch where none is on the pick's own", () => {
  expect(
    ids([{ host: "local", id: "local-main" }], "far", [on("far", "dev")], [on("local", "main")]),
  ).toEqual(["far-dev"])
})

it("leaves a checkout to the repository of the pick's host that is on its branch, picked or not", () => {
  const known = [on("local", "main"), on("local", "dev")]
  expect(ids([{ host: "local", id: "local-main" }], "far", [on("far", "dev")], known)).toEqual([
    null,
  ])
})

it("gives no pick a checkout that was picked on the host itself", () => {
  const picks = [
    { host: "local", id: "local-main" },
    { host: "far", id: "far-dev" },
  ]
  expect(ids(picks, "far", [on("far", "dev")], [on("local", "main")])).toEqual([null, "far-dev"])
})

it("gives a pick the next free checkout where another host's pick took the first", () => {
  const picks = [
    { host: "local", id: "local-main" },
    { host: "box", id: "box-dev" },
  ]
  const known = [on("local", "main"), on("box", "dev")]
  expect(ids(picks, "far", [on("far", "dev"), on("far", "qa")], known)).toEqual([
    "far-qa",
    "far-dev",
  ])
})
