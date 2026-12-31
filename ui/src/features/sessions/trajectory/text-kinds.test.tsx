// @vitest-environment jsdom

/**
 * The text of the steps that carry it whole, drawn by its kind (desktop-app,
 * "JSON text in the console").
 */

import { fireEvent, screen, waitFor } from "@testing-library/react"
import { expect, it } from "vitest"

import type { StepDto } from "@/api"
import { renderScreen } from "@/test/harness"
import { anErrorStep, anId, aPermissionStep } from "@/test/trajectory"

import { PermissionBlock } from "./permission-block"
import { StepDetail } from "./step-detail"

const TURN = "01JTURN00000000000000000001"

/** Draw a step and open its detail under its row. */
function drawn(step: StepDto) {
  renderScreen(<StepDetail host="local" sessionId="s" step={step} now="2026-11-14T10:01:00Z" />)
  fireEvent.click(document.querySelector("button[data-step-id]") as HTMLElement)
  return document.querySelector("[data-step-detail]") as HTMLElement
}

it("draws a note as Markdown", () => {
  const body = drawn({
    type: "note",
    id: anId(),
    turn_id: TURN,
    lane: "main",
    created_at: "2026-11-14T10:00:10Z",
    origin: "notice",
    severity: "warning",
    text: "Mind the **gap**",
  })
  expect(body.querySelector('[data-section="warning"] strong')?.textContent).toBe("gap")
})

it("draws an error and its diagnosis as Markdown", () => {
  const body = drawn(anErrorStep(TURN, { text: "It **broke**", diagnosis: "Try `again`" }))
  expect(body.querySelector('[data-section="error"] strong')?.textContent).toBe("broke")
  expect(body.querySelector('[data-section="diagnosis"] code')?.textContent).toBe("again")
})

it("draws the error of a compaction as Markdown", () => {
  const body = drawn({
    type: "compaction",
    id: anId(),
    turn_id: TURN,
    lane: "main",
    created_at: "2026-11-14T10:00:12Z",
    compaction_id: "c1",
    status: "failed",
    summary: [],
    error: "Too **long**",
  } as StepDto)
  expect(body.querySelector('[data-section="error"] strong')?.textContent).toBe("long")
})

it("draws the summary of a finished compaction as Markdown", () => {
  const body = drawn({
    type: "compaction",
    id: anId(),
    turn_id: TURN,
    lane: "main",
    created_at: "2026-11-14T10:00:12Z",
    compaction_id: "c2",
    status: "completed",
    summary: [{ type: "text", text: "Kept the **plan**" }],
  } as StepDto)
  expect(body.querySelector('[data-section="summary"] strong')?.textContent).toBe("plan")
})

it("shows no summary for a compaction that has none, as before", () => {
  const body = drawn({
    type: "compaction",
    id: anId(),
    turn_id: TURN,
    lane: "main",
    created_at: "2026-11-14T10:00:12Z",
    compaction_id: "c3",
    status: "completed",
    summary: [],
  } as StepDto)
  expect(body.querySelector('[data-section="summary"]')).toBeNull()
  expect(body.textContent).toContain("Nothing to show.")
})

it("shows the error of a failed compaction, and no summary beside it", () => {
  const body = drawn({
    type: "compaction",
    id: anId(),
    turn_id: TURN,
    lane: "main",
    created_at: "2026-11-14T10:00:12Z",
    compaction_id: "c4",
    status: "failed",
    summary: [{ type: "text", text: "Kept the plan" }],
    error: "Too **long**",
  } as StepDto)
  expect(body.querySelector('[data-section="error"] strong')?.textContent).toBe("long")
  expect(body.querySelector('[data-section="summary"]')).toBeNull()
})

it("draws the picture in the summary of a compaction, with no text section", () => {
  const body = drawn({
    type: "compaction",
    id: anId(),
    turn_id: TURN,
    lane: "main",
    created_at: "2026-11-14T10:00:12Z",
    compaction_id: "c5",
    status: "completed",
    summary: [{ type: "image", blob: "/v1/blob/1", mime_type: "image/png" }],
  } as StepDto)
  expect(body.querySelector('[data-section="summary"]')).toBeNull()
  expect(body.querySelector("img")).not.toBeNull()
})

it("shows nothing for a summary of empty text, as before", () => {
  const body = drawn({
    type: "compaction",
    id: anId(),
    turn_id: TURN,
    lane: "main",
    created_at: "2026-11-14T10:00:12Z",
    compaction_id: "c6",
    status: "completed",
    summary: [{ type: "text", text: "" }],
  } as StepDto)
  expect(body.textContent).toContain("Nothing to show.")
})

it("draws the permission question as Markdown, in its step and in its card", () => {
  const step = aPermissionStep(TURN, { question: "Allow **this** call?" })
  const body = drawn(step)
  expect(body.querySelector("strong")?.textContent).toBe("this")
  renderScreen(<PermissionBlock step={step} />)
  expect(screen.getAllByText("this")).toHaveLength(2)
})

it("draws the permission question as Markdown when it equals the tool title", () => {
  const base = aPermissionStep(TURN, {})
  const step = {
    ...base,
    tool: { ...base.tool, title: "Allow **this** call?" },
    question: "Allow **this** call?",
  }
  renderScreen(<PermissionBlock step={step} />)
  expect(screen.getByText("this").tagName).toBe("STRONG")
  expect(document.body.textContent).not.toContain("**")
})

it("keeps the highlight of untrusted text in inline and fenced code", async () => {
  const body = drawn(
    anErrorStep(TURN, {
      text: "<<<untrusted>>>run `rm -rf x`\n\n```sh\nls\n```<<<end untrusted>>>",
    }),
  )
  await waitFor(() => expect(body.querySelectorAll('[data-section="error"] mark').length).toBe(3))
  const marks = [...body.querySelectorAll('[data-section="error"] mark')].map((m) => m.textContent)
  expect(marks.some((m) => m?.includes("rm -rf x"))).toBe(true)
  expect(marks.some((m) => m?.includes("ls"))).toBe(true)
})
