import { expect, it } from "vitest"
import { aMessageStep, aToolStep } from "@/test/trajectory"
import { mergeInOrder, runSteps } from "./run-order"

const ids = (steps: readonly { id: string }[]) => steps.map((step) => step.id)

it("keeps the daemon's order when the lists share no step", () => {
  const older = [aToolStep("t", { id: "zz" }), aToolStep("t", { id: "yy" })]
  const newer = [aMessageStep("t", { id: "aa:output:1" }), aToolStep("t", { id: "bb" })]
  expect(ids(mergeInOrder(older, newer))).toEqual(["zz", "yy", "aa:output:1", "bb"])
})

it("puts a step it does not hold beside the step before it, and the newer version wins", () => {
  const a = aToolStep("t", { id: "q", title: "old" })
  const b = aToolStep("t", { id: "p" })
  const c = aToolStep("t", { id: "r" })
  const merged = mergeInOrder([a, c], [{ ...a, title: "new" }, b, c])
  expect(ids(merged)).toEqual(["q", "p", "r"])
  expect(merged[0]).toMatchObject({ title: "new" })
})

it("cuts a run from its first step to its cursor by position", () => {
  const steps = ["m", "b", "a", "z:output:1", "c"].map((id) => aToolStep("t", { id }))
  expect(ids(runSteps(steps, { id: "b", before: "z:output:1" }))).toEqual(["b", "a"])
  expect(ids(runSteps(steps, { id: "z:output:1", before: null }))).toEqual(["z:output:1", "c"])
  expect(runSteps(steps, { id: "missing", before: null })).toEqual([])
})
