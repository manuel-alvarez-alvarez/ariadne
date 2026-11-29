// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, expect, it } from "vitest"

import type { QuestionDto } from "@/api"
import { aQuestionStep, aTurn } from "@/test/trajectory"

import { TrajectoryFind } from "./find-slot"

afterEach(cleanup)

it("finds a choice of a later field of a question form the transcript draws", () => {
  const turn = aTurn()
  const question = aQuestionStep(turn.id, { options: [{ id: "Yes", label: "Yes" }] })
  turn.shown = [question]
  const form = {
    id: question.request_id,
    session_id: "session",
    created_at: "2026-11-14T10:00:40Z",
    message: "Answer",
    schema: {
      type: "object",
      properties: {
        a: { type: "string", title: "First", oneOf: [{ const: "Yes", title: "Yes" }] },
        b: { type: "string", title: "Store", oneOf: [{ const: "SQLite", title: "SQLite" }] },
      },
    },
  }
  render(
    <div data-console>
      <TrajectoryFind
        turns={[turn]}
        pages={{}}
        forms={{ [question.request_id]: form as unknown as QuestionDto }}
        older={false}
        loading={false}
        loadOlder={() => {}}
      />
    </div>,
  )
  fireEvent.click(screen.getByRole("button", { name: "Find in transcript" }))
  fireEvent.change(screen.getByRole("textbox", { name: "Find in transcript" }), {
    target: { value: "SQLite" },
  })
  expect(screen.getByRole("status").textContent).toContain("1 of 1")
  // A choice of the first field is in the step and in the form: it counts once.
  fireEvent.change(screen.getByRole("textbox", { name: "Find in transcript" }), {
    target: { value: "Yes" },
  })
  expect(screen.getByRole("status").textContent).toContain("1 of 1")
})
