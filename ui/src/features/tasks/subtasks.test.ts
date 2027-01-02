import { expect, it } from "vitest"

import { aTask } from "@/test/fixtures"
import { parentTitle } from "./subtasks"

it("names the parent by its own field first", () => {
  const task = aTask({ parent_title: "Of the task" })
  expect(parentTitle(task, "Of the source host")).toBe("Of the task")
  expect(parentTitle(task, undefined)).toBe("Of the task")
})

it.each([null, undefined])(
  "names the parent of a task with the field %s by its host, or as a parent",
  (parent_title) => {
    const task = aTask({ parent_title })
    expect(parentTitle(task, "Of the source host")).toBe("Of the source host")
    expect(parentTitle(task, undefined)).toBe("Parent task")
  },
)
