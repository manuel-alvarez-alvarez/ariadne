import { expect, it, test } from "vitest"
import type { StepDto, TurnDto } from "@/api"
import { aMessageStep, aToolStep } from "@/test/trajectory"
import { mergeInOrder, placeShown, runSteps } from "./run-order"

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
})

it("cuts a run whose first step is outside a tail list from the head of the list", () => {
  const tail = ["02", "03"].map((id) => aToolStep("t", { id, status: "running" }))
  expect(ids(runSteps(tail, { id: "01", before: null }))).toEqual(["02", "03"])
  expect(ids(runSteps(tail, { id: "01", before: "03" }))).toEqual(["02"])
  expect(runSteps(tail, { id: "01", before: "02" })).toEqual([])
  expect(runSteps(tail, { id: "01", before: "99" })).toEqual([])
})

test("an unread old run keeps a late tool by its place", () => {
  const step = (id: string, place: number) => ({ id, place, type: "tool_call" }) as StepDto
  const segments = [
    { type: "run", id: "first", before: "middle" },
    { type: "message", id: "middle" },
    { type: "run", id: "new", before: null },
  ] as TurnDto["segments"]
  const ordered = placeShown([step("fresh", 5), step("late", 1)], [step("middle", 3)], segments)
  expect(runSteps(ordered, { id: "first", before: "middle" }, segments).map((s) => s.id)).toEqual([
    "late",
  ])
  expect(runSteps(ordered, { id: "new", before: null }, segments).map((s) => s.id)).toEqual([
    "fresh",
  ])
})
