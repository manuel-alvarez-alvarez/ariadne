/**
 * What a run did, in the words of the terminal console's run handle (sessions-terminals-and-logs,
 * "Content of a run handle").
 */

import { expect, it } from "vitest"

import type { StepDto, TurnDto } from "@/api"
import { aMessageStep, anId, aQuestionStep, aToolStep } from "@/test/trajectory"

import { runLabel, segmentsOf } from "./run-summary"

type Run = Extract<TurnDto["segments"][number], { type: "run" }>

const TURN = "01JTURNSUMMARY000000000001"

function run(steps: number, completed: number): Run {
  return {
    type: "run",
    id: anId(),
    before: null,
    steps,
    completed,
    failed: 0,
    cancelled: 0,
    interrupted: 0,
    running: 0,
    messages: 0,
    questions: 0,
    started_at: "2026-11-14T10:00:00Z",
    ended_at: "2026-11-14T10:00:04Z",
  }
}

const call = (kind: string, subject: string) => aToolStep(TURN, { kind, subject })

it("says Explored for reads and searches alone, and counts the distinct paths a read read", () => {
  const steps = [
    call("read", "src/a.rs"),
    call("read", "src/b.rs"),
    call("read", "src/a.rs"),
    call("read", "src/c.rs"),
    call("search", "validate_stack"),
  ]
  expect(runLabel(run(5, 5), steps)).toBe("Explored 3 files · 1 search")
})

it("says the verbs in order where the run did more than read", () => {
  const steps = [
    call("read", "src/a.rs"),
    call("read", "src/b.rs"),
    call("edit", "src/a.rs"),
    call("execute", "cargo test"),
    call("execute", "cargo fmt"),
  ]
  expect(runLabel(run(5, 5), steps)).toBe("Read 2 files · edited 1 file · ran 2 commands")
})

it("counts the calls of a run whose steps the console does not hold", () => {
  expect(runLabel(run(4, 4), undefined)).toBe("4 tools")
})

it("says Thinking for a run with no call, and counts the steps of one with no thought", () => {
  const thought: StepDto = {
    type: "thought",
    id: anId(),
    turn_id: TURN,
    lane: "main",
    created_at: "2026-11-14T10:00:00Z",
    streaming: false,
    content: [{ type: "text", text: "Considering" }],
  }
  expect(runLabel(run(1, 0), [thought])).toBe("Thinking")
  expect(runLabel(run(1, 0), undefined)).toBe("Thinking")
  const note: StepDto = {
    type: "note",
    id: anId(),
    turn_id: TURN,
    lane: "main",
    created_at: "2026-11-14T10:00:00Z",
    origin: "notice",
    severity: "info",
    text: "Noted",
  }
  expect(runLabel(run(1, 0), [note])).toBe("1 step")
})

it("splits the steps of a turn with no segments at each message and question", () => {
  const read = call("read", "src/a.rs")
  const message = aMessageStep(TURN)
  const failed = aToolStep(TURN, { status: "failed" })
  const question = aQuestionStep(TURN)
  const segments = segmentsOf([read, message, failed, question], false)
  expect(segments.map((segment) => segment.type)).toEqual(["run", "message", "run", "question"])
  const [first, , second] = segments as [Run, unknown, Run]
  expect([first.id, first.before, first.completed]).toEqual([read.id, message.id, 1])
  expect([second.id, second.before, second.failed]).toEqual([failed.id, question.id, 1])
})
