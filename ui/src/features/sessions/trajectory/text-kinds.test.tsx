// @vitest-environment jsdom

/** The text of the steps that carry it whole, drawn by its kind (spec 015 rule 118). */

import { screen, waitFor } from "@testing-library/react"
import { expect, it } from "vitest"

import type { StepDto } from "@/api"
import { renderScreen } from "@/test/harness"
import { anErrorStep, anId, aPermissionStep } from "@/test/trajectory"

import { PermissionCard } from "./permission-card"
import { StepBody } from "./step-detail"

const TURN = "01JTURN00000000000000000001"

function drawn(step: StepDto) {
  renderScreen(<StepBody host="local" sessionId="s" step={step} now="2026-11-14T10:01:00Z" />)
  return document.body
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

it("draws the permission question as Markdown, in its step and in its card", () => {
  const step = aPermissionStep(TURN, { question: "Allow **this** call?" })
  const body = drawn(step)
  expect(body.querySelector("strong")?.textContent).toBe("this")
  renderScreen(
    <PermissionCard
      step={step}
      selected={0}
      answering={null}
      onSelect={() => {}}
      onAnswer={() => {}}
      onKeyDown={() => false}
    />,
  )
  expect(screen.getAllByText("this")).toHaveLength(2)
})

it("draws the permission question as Markdown when it equals the tool title", () => {
  const base = aPermissionStep(TURN, {})
  const step = {
    ...base,
    tool: { ...base.tool, title: "Allow **this** call?" },
    question: "Allow **this** call?",
  }
  renderScreen(
    <PermissionCard
      step={step}
      selected={0}
      answering={null}
      onSelect={() => {}}
      onAnswer={() => {}}
      onKeyDown={() => false}
    />,
  )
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
