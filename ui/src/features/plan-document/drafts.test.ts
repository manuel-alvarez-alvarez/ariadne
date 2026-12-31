import { expect, it } from "vitest"

import { moveProblems } from "./drafts"

const FROM = "a\nb\nc\nd"
const at = (...lines: number[]) => lines.map((line) => ({ line, message: `was ${line}` }))
const moved = (to: string) => moveProblems(at(1, 2, 3, 4), FROM, to).map(({ line }) => line)

it("moves each problem to the line that its own line became", () => {
  expect(moved(FROM)).toEqual([1, 2, 3, 4])
  // Two lines more before the third.
  expect(moved("a\nb\nx\ny\nc\nd")).toEqual([1, 2, 5, 6])
  // The second line is gone: its problem stays where it was.
  expect(moved("a\nc\nd")).toEqual([1, 1, 2, 3])
  expect(moved("a\nB\nc\nd")).toEqual([1, 2, 3, 4])
  expect(moved("")).toEqual([1, 1, 1, 1])
})
