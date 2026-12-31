/**
 * The keycap of a question choice (desktop-app,
 * "Answer of a form elicitation", "Question in the order of its turn") in Chromium
 * and WebKit: the labels of all choices start at one column, also from
 * choice 10; the keycap sits on the first line of a label that wraps or has a
 * description; and it reads on a selected button in both themes.
 */

import { cleanup, render } from "@testing-library/react"
import { afterEach, expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import { aQuestionStep } from "@/test/trajectory"

import { QuestionMessage } from "../trajectory/question-message"
import { FormCard } from "./form-card"
import type { FormQuestion } from "./form-questions"

afterEach(() => {
  cleanup()
  document.documentElement.classList.remove("dark")
})

const LONG = "A label so long that it has to wrap onto a second and a third line in a narrow box"

const CHOICES = Array.from({ length: 12 }, (_, i) => ({
  value: `c${i + 1}`,
  title: i === 2 ? LONG : `Choice ${i + 1}`,
  description: i === 4 ? "A description of the fifth choice" : undefined,
}))

const QUESTION: FormQuestion = {
  id: "Q1",
  message: "Which one?",
  createdAt: "2026-11-14T10:00:00Z",
  fields: [
    { key: "pick", title: "pick", required: true, kind: { type: "single", choices: CHOICES } },
  ],
}

function form() {
  const view = render(
    <div style={{ width: 280 }}>
      <FormCard host="local" sessionId="s" question={QUESTION} live autoFocus={false} />
    </div>,
  )
  return Array.from(view.container.querySelectorAll<HTMLElement>("[data-choice]"))
}

function list() {
  const step = aQuestionStep("t", {
    options: CHOICES.map((c) => ({ id: c.value, label: c.title, description: c.description })),
  })
  const view = render(
    <div style={{ width: 280 }}>
      <QuestionMessage step={step} />
    </div>,
  )
  return Array.from(view.container.querySelectorAll<HTMLElement>("li"))
}

const pick = (rows: HTMLElement[], at: number) => rows[at] as HTMLElement
const key = (row: HTMLElement) => row.querySelector("[data-choice-key]") as HTMLElement
/** The label next to the keycap: the sibling the keycap is in front of. */
const label = (row: HTMLElement) => key(row).nextElementSibling as HTMLElement
const near = (a: number, b: number) => expect(Math.abs(a - b)).toBeLessThanOrEqual(1)

function expectAligned(rows: HTMLElement[]) {
  expect(rows).toHaveLength(12)
  const left = key(pick(rows, 0)).getBoundingClientRect().left
  const start = label(pick(rows, 0)).getBoundingClientRect().left
  for (const row of rows) {
    near(key(row).getBoundingClientRect().left, left)
    // Choices 10 to 12 have two digits and start their label at the same column.
    near(label(row).getBoundingClientRect().left, start)
  }
  // A wrapped label and a label with a description keep the keycap on the first line.
  for (const at of [2, 4]) {
    const keycap = key(pick(rows, at)).getBoundingClientRect()
    const text = label(pick(rows, at)).getBoundingClientRect()
    expect(label(pick(rows, at)).getBoundingClientRect().height).toBeGreaterThan(keycap.height)
    expect(keycap.top).toBeGreaterThanOrEqual(text.top - 1)
    expect(keycap.bottom).toBeLessThan(text.top + keycap.height * 1.5)
  }
}

it("starts every label of the form at one column and keeps the keycap on the first line", () => {
  expectAligned(form())
})

it("starts every label of the choice list at one column and keeps the keycap on the first line", () => {
  expectAligned(list())
})

/** A colour as the browser draws it, as 0..255 channels. */
function channels(css: string): [number, number, number] {
  const canvas = document.createElement("canvas")
  canvas.width = canvas.height = 1
  const context = canvas.getContext("2d", { willReadFrequently: true }) as CanvasRenderingContext2D
  context.fillStyle = css
  context.fillRect(0, 0, 1, 1)
  const [r, g, b] = context.getImageData(0, 0, 1, 1).data
  return [r ?? 0, g ?? 0, b ?? 0]
}

function luminance(css: string) {
  const [r, g, b] = channels(css).map((v) => {
    const s = v / 255
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
  }) as [number, number, number]
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

function contrast(a: string, b: string) {
  const [x, y] = [luminance(a), luminance(b)]
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}

for (const theme of ["light", "dark"]) {
  it(`reads on a selected choice button in the ${theme} theme`, async () => {
    if (theme === "dark") document.documentElement.classList.add("dark")
    const rows = form()
    const button = pick(rows, 0)
    await userEvent.click(button)
    // A pick of the last step sends the answer; the button keeps the selected style either way.
    const selected = pick(rows, 0)
    await expect.poll(() => selected.getAttribute("aria-pressed")).toBe("true")
    const keycap = key(selected)
    const style = getComputedStyle(keycap)
    expect(contrast(style.color, style.backgroundColor)).toBeGreaterThanOrEqual(4.5)
    // The keycap is its own surface: it differs from the selected button behind it.
    expect(style.backgroundColor).not.toBe(getComputedStyle(selected).backgroundColor)
    expect(style.borderTopWidth).not.toBe("0px")
  })
}
