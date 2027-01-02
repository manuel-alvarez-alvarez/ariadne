import { expect, it } from "vitest"

import { aTask } from "@/test/fixtures"
import { parentTitle } from "./subtasks"

const context = (title: string | null) =>
  aTask({
    execution_context: {
      source_goal: title === null ? null : { daemon_id: "source", title, description: "" },
      source_daemon_id: "source",
      execution_owner: "worker",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    } as ReturnType<typeof aTask>["execution_context"],
  })

it("names the parent by its own field first", () => {
  const task = { ...context("Saved"), parent_title: "Of the task" }
  expect(parentTitle(task, "Of the source host")).toBe("Of the task")
})

it("names the parent of a task with no such field by its host, its source, or as a parent", () => {
  expect(parentTitle(context("Saved"), "Of the source host")).toBe("Of the source host")
  expect(parentTitle(context("Saved"), undefined)).toBe("Saved")
  expect(parentTitle(context(null), undefined)).toBe("Parent task")
})
